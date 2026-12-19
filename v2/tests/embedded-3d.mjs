// Exercise the installed private host over loopback. No direct Wasm calls
// from the test. Player input and the example page drive the connection.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { button, feedback, launch, mesa, shown, state } from './game-page.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const archive = resolve(root, process.env.KWT_HOST_ARCHIVE ?? 'target/kwt-host.tar.gz')
const game = resolve(root, process.env.KWT_GAME_DIST ?? 'target/kwt-game-web')

test('installed host connects two game tabs and handles a lost response', {
  timeout: mesa ? 1_200_000 : 360_000,
}, async t => {
  const cwd = mkdtempSync(join(tmpdir(), 'kwt-embed-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  writeFileSync(join(cwd, 'package.json'), '{"name":"embed","private":true,"type":"module"}')
  const args = ['install', '--offline', '--ignore-scripts', '--no-audit', '--no-fund', '--no-save', archive]
  if (process.env.npm_execpath) execFileSync(process.execPath, [process.env.npm_execpath, ...args], { cwd })
  else execFileSync('npm', args, { cwd })
  const { serve } = await import(pathToFileURL(join(cwd, 'node_modules/@kwt/host/examples/serve.mjs')))
  const server = await serve(game)
  t.after(() => server.close())
  const url = 'http://127.0.0.1:' + server.address().port
  const browser = await launch()
  const errors = []
  t.after(async () => {
    if (!t.passed) for (const error of errors) t.diagnostic(error)
    await browser.close()
  })
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, reducedMotion: 'reduce' })
  ctx.setDefaultTimeout(mesa ? 150_000 : 45_000)
  await ctx.route('**/*', route => {
    const target = new URL(route.request().url())
    return target.origin === url ? route.continue() : route.abort()
  })
  const open = async () => {
    const p = await ctx.newPage()
    p.on('pageerror', e => errors.push(e.message))
    p.on('console', m => {
      if (/panicked|unreachable|Tried inserting the resource|Rejoining local network/.test(m.text())) {
        errors.push(m.text())
      }
    })
    await p.goto(url + '/?network&mute=1', { waitUntil: 'domcontentloaded' })
    await p.waitForFunction(() => window.__kwtycoon_bridge?.app_state === 'Playing' &&
      window.__kwtycoon_bridge.perspective && document.getElementById('game-launch').hidden)
    return p
  }
  const a = await open()
  const b = await open()
  await shown(a, 'Release control')
  await shown(b, 'Release control', false)
  const price = async page => {
    await button(page, 'Manage station')
    await button(page, 'Pricing')
    await button(page, 'Increase EnergyPrice')
  }
  await price(b)
  await feedback(b, 'View only')
  assert.ok((await state(b)).notices.includes('Price per kWh'), 'observer can review the refusal')
  assert.ok(!(await state(a)).notices.includes('Price per kWh'), 'refusals stay in the originating tab')
  await button(b, 'Close station panel')

  const writes = []
  await a.route(url + '/poll', async route => {
    const { batch } = route.request().postDataJSON()
    if (!batch) return route.continue()
    const response = await route.fetch()
    const { replies } = await response.json()
    writes.push({ batch, replies })
    if (writes.length === 1) return route.abort('failed')
    await route.fulfill({ response })
  })
  await price(a)
  await feedback(a, 'Price per kWh')
  await button(a, 'Close station panel')
  assert.equal(writes.length, 2)
  assert.deepEqual(writes[0], writes[1])
  assert.deepEqual(writes[0].replies.map(reply => reply.request), writes[0].batch.requests)
  assert.equal(writes[0].replies[0].outcome.status, 'applied')
  await a.unroute(url + '/poll')
  const before = (await state(a)).game_time
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(b, 'Menu')
  await shown(b, 'Back to station')
  await button(a, 'Network control')
  await shown(a, 'Release control', false)
  await shown(b, 'Back to station')
  await button(b, 'Back to station')
  await shown(b, 'Release control')
  assert.notEqual((await state(a)).game_time, before)
  await button(b, 'Release control')
  for (const tab of [a, b]) {
    await shown(tab, 'Release control', false)
    await shown(tab, 'Network control')
  }
  assert.deepEqual(errors, [])
})
