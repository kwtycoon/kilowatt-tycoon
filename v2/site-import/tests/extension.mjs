// A real MV3 extension in a temporary Chrome profile. No site permissions
// on the shipping demo. Only the second, throwaway test plugin gets a match.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createServer } from 'node:http'
import { cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import Ajv from 'ajv'
import { chromium } from 'playwright'

const pack = resolve(process.env.KWT_EXTENSION_DIR ?? fileURLToPath(new URL('../../../target/kwt-extension/', import.meta.url)))
const contract = new URL('../contract/v1/', import.meta.url)
const json = async path => JSON.parse(await readFile(new URL(path, contract), 'utf8'))
const ajv = new Ajv().addSchema(await json('snapshot.schema.json'), 'snapshot.schema.json')
const valid = ajv.compile(await json('messages.schema.json'))

async function chrome(t, folder) {
  const ctx = await chromium.launchPersistentContext('', {
    channel: 'chromium', headless: true, viewport: { width: 1440, height: 940 },
    args: ['--load-extension=' + folder, '--disable-extensions-except=' + folder, '--enable-webgl', '--mute-audio',
      ...(process.platform === 'darwin' ? ['--use-gl=angle', '--use-angle=metal', '--enable-gpu'] : ['--enable-unsafe-swiftshader'])],
  })
  const issues = []
  t.after(async () => {
    await ctx.close()
    assert.deepEqual(issues, [])
  })
  const worker = ctx.serviceWorkers()[0] ?? await ctx.waitForEvent('serviceworker')
  const base = 'chrome-extension://' + new URL(worker.url()).host
  t.diagnostic(await worker.evaluate(() => navigator.userAgent))
  const page = await ctx.newPage()
  page.setDefaultTimeout(60_000)
  page.on('pageerror', error => issues.push(error.message))
  page.on('console', m => {
    if (m.type() === 'error' && /Content Security Policy|panicked|unreachable|unsafe-eval/i.test(m.text())) issues.push(m.text())
  })
  async function offline() {
    ctx.on('request', request => {
      if (/^https?:/.test(request.url())) issues.push(request.url())
    })
    await ctx.setOffline(true)
  }
  return { page, base, offline }
}

async function state(page, base) {
  const frame = await (await page.locator('iframe').elementHandle()).contentFrame()
  assert.ok(frame.url().startsWith(base + '/game/index.html#embed='))
  await frame.waitForFunction(() => window.__kwtycoon_bridge?.app_state === 'Playing' &&
    window.__kwtycoon_bridge.station_open && document.querySelector('#game-launch').hidden)
  return frame.evaluate(() => {
    const { speed, site_kw, drivers, active_sessions } = window.__kwtycoon_bridge
    return { speed, site_kw, drivers, active_sessions, released: !('kwSiteOpening' in window || 'kwSiteReport' in window) }
  })
}

function check(events, terminal = 'kwt:started') {
  for (const event of events) assert.ok(valid(event), ajv.errorsText(valid.errors))
  assert.equal(events[0].type, 'kwt:ready')
  assert.equal(new Set(events.map(e => e.request_id)).size, 1)
  assert.equal(events.at(-1).type, terminal)
  return events.at(-1)
}

test('the unpacked offline game boots a real depot, reloads and switches to a repairable fault', async t => {
  const manifest = JSON.parse(await readFile(join(pack, 'manifest.json')))
  assert.equal(manifest.manifest_version, 3)
  for (const field of ['host_permissions', 'permissions', 'content_scripts']) assert.ok(!manifest[field])
  const { page, base, offline } = await chrome(t, pack)
  await offline()
  await page.goto(base + '/locations/index.html?traffic=off')
  await page.evaluate(() => {
    window.events = []
    addEventListener('message', e => {
      if (e.source === document.querySelector('iframe')?.contentWindow && e.data?.type?.startsWith('kwt:')) {
        window.events.push(e.data)
      }
    })
  })
  async function receipt() {
    await page.waitForFunction(() => ['kwt:started', 'kwt:error'].includes(window.events.at(-1)?.type))
    const events = await page.evaluate(() => window.events.splice(0))
    assert.deepEqual(events.map(e => e.type), ['kwt:ready', 'kwt:accepted', 'kwt:started'])
    return check(events)
  }
  await page.locator('[data-id=depot] .visit').click()
  const first = await receipt()
  assert.deepEqual([first.cabinets, first.occupied_bays, first.restored_sessions], [20, 19, 19])
  const one = first.positions[0]
  assert.deepEqual([one.capacity_w, one.limit_kw, one.instantaneous_kw], [350000, 120, 85])
  assert.deepEqual(await state(page, base), { speed: 'RealTime', drivers: 19, active_sessions: 19, site_kw: 1555, released: true })
  const frame = await (await page.locator('iframe').elementHandle()).contentFrame()
  await frame.evaluate(() => location.reload())
  const refreshed = await receipt()
  assert.notEqual(refreshed.request_id, first.request_id)
  assert.ok(refreshed.positions[0].measurement.measured_at > one.measurement.measured_at)
  await state(page, base)
  await page.selectOption('#switch', 'service')
  const service = await receipt()
  assert.equal(service.faulted_cabinets, 2)
  assert.equal(service.cabinets, 4)
  assert.deepEqual(service.positions.find(p => p.uid === 'DC-81').fault,
    { type: 'cable_damage', connector_id: '2', source: 'supplied', game_lead: 'B' })
  assert.equal(service.positions.find(p => p.uid === 'DC-82').fault.type, 'firmware_fault')
  assert.equal(service.positions.some(p => p.uid === 'DC-01'), false)
  assert.equal((await state(page, base)).drivers, 1)
  assert.match(await page.locator('#outcome').textContent(), /2 faults/)
  assert.match(await page.locator('#notes').textContent(), /cable damage/)
  if (process.env.KWT_TEST_MEDIA_DIR) {
    const scene = await (await page.locator('iframe').elementHandle()).contentFrame()
    const start = await scene.evaluate(() => window.__kwtycoon_bridge.game_time)
    await scene.waitForFunction(at => window.__kwtycoon_bridge.game_time > at + 4, start)
    await page.screenshot({ path: join(process.env.KWT_TEST_MEDIA_DIR, 'service-plaza.png') })
  }
  await page.locator('#back').click()
  assert.equal(await page.locator('iframe').count(), 0)
})

test('a content script on a SaaS page can launch game/index.html offline and observe failures', async t => {
  const dir = await mkdtemp(join(tmpdir(), 'kwt-test-extension-'))
  t.after(() => rm(dir, { force: true, recursive: true }))
  const portal = createServer((_req, res) => {
    res.setHeader('Content-Type', 'text/html')
    res.end('<!doctype html><body><h1>Mock portal</h1></body>')
  })
  await new Promise(resolve => portal.listen(0, '127.0.0.1', resolve))
  t.after(() => portal.close())
  const origin = 'http://127.0.0.1:' + portal.address().port
  const matches = ['http://127.0.0.1/*']
  const manifest = JSON.parse(await readFile(join(pack, 'manifest.json')))
  await cp(join(pack, 'game'), join(dir, 'game'), { recursive: true })
  await writeFile(join(dir, 'manifest.json'), JSON.stringify({
    ...manifest, name: 'KWT content script test',
    content_scripts: [{ matches, js: ['demo.js'] }],
    web_accessible_resources: [{ resources: ['game/index.html'], matches }],
  }))
  const snapshots = {
    invalid: await json('fixtures/invalid-connectors.json'),
    misplaced: { location: await json('fixtures/valid-location.json'), pads: [[999, 999]] },
    faults: await json('fixtures/valid-faults.json'),
  }
  await writeFile(join(dir, 'worker.js'), `
    const data = ` + JSON.stringify(snapshots) + `
    chrome.runtime.onMessage.addListener((key, sender, respond) => {
      if (sender.origin === '` + origin + `' && sender.frameId === 0 && Object.hasOwn(data, key)) respond(data[key])
    })
  `)
  const helper = (await readFile(new URL('../client.mjs', import.meta.url), 'utf8')).replace('export function mountSite', 'function mountSite')
  await writeFile(join(dir, 'demo.js'), helper + `
    let game
    const output = document.createElement('output')
    document.body.append(output)
    for (const key of ['invalid', 'misplaced', 'faults']) {
      const button = document.createElement('button')
      document.body.append(button)
      button.textContent = key
      button.onclick = () => {
        game?.close()
        const log = []
        output.textContent = ''
        const frame = document.createElement('iframe')
        frame.width = 1380
        frame.height = 810
        document.body.append(frame)
        game = mountSite(frame, chrome.runtime.getURL('game/index.html'),
          () => chrome.runtime.sendMessage(key), event => {
            log.push(event)
            if (['kwt:error','kwt:started'].includes(event.type)) output.textContent = JSON.stringify(log)
          })
      }
    }
  `)
  const { page, base, offline } = await chrome(t, dir)
  await page.goto(origin)
  await page.getByRole('button', { name: 'invalid' }).waitFor()
  await offline()
  const play = async id => {
    await page.getByRole('button', { name: id }).click()
    await page.waitForFunction(() => document.querySelector('output').textContent.length > 0)
    return JSON.parse(await page.locator('output').textContent())
  }
  const invalid = await play('invalid')
  assert.equal(check(invalid, 'kwt:error').code, 'NO_CONNECTORS')
  assert.equal(invalid.length, 2)
  const misplaced = await play('misplaced')
  const failure = check(misplaced, 'kwt:error')
  assert.equal(misplaced[1].type, 'kwt:accepted')
  assert.equal(failure.code, 'PLACEMENT_FAILED')
  assert.equal(failure.field, '/pads/0')
  const report = check(await play('faults'))
  assert.deepEqual([report.cabinets, report.faulted_cabinets, report.occupied_bays, report.restored_sessions], [3, 3, 1, 0])
  assert.equal(report.positions[2].fault.type, 'stuck_connector')
  const game = await state(page, base)
  assert.equal(game.site_kw, 0)
  assert.equal(game.drivers, 1)
})
