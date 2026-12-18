// Run against the two real origins started by npm run viewer:mock.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { chromium } from 'playwright'
import { sites } from '../demo/network.mjs'

const base = process.env.KWT_MOCK_URL ?? 'http://127.0.0.1:8794/'

async function visit(t) {
  const browser = await chromium.launch({
    args: ['--enable-webgl', '--mute-audio', ...(process.platform === 'darwin'
      ? ['--use-gl=angle', '--use-angle=metal', '--enable-gpu']
      : ['--enable-unsafe-swiftshader'])],
  })
  t.after(() => browser.close())
  const page = await browser.newPage({ viewport: { width: 1440, height: 940 } })
  page.setDefaultTimeout(60_000)
  const errors = []
  page.on('pageerror', e => errors.push(e.message))
  page.on('console', msg => {
    if (msg.type() === 'error' && /panicked|unreachable/.test(msg.text())) errors.push(msg.text())
  })
  t.after(() => assert.deepEqual(errors, []))
  // Count what the host actually sent. The mock clock advances between clicks.
  await page.addInitScript(() => {
    window.addEventListener('message', event => {
      if (event.source !== parent || event.data?.type !== 'kwt:open') return
      const { location, sessions } = event.data.site
      window.receipt = { id: location.id, first: sessions[0]?.last_updated,
        units: location.evses.length, active: sessions.length }
    })
  })
  await page.goto(base)
  await page.locator('.visit').first().waitFor()
  assert.equal(await page.locator('.visit').count(), sites.length)
  return page
}

async function playing(page, id) {
  const iframe = page.locator('iframe')
  await iframe.waitFor()
  assert.equal(await iframe.count(), 1)
  const frame = await (await iframe.elementHandle()).contentFrame()
  await frame.waitForFunction(id => window.receipt?.id === id &&
    window.__kwtycoon_bridge?.app_state === 'Playing' &&
    window.__kwtycoon_bridge?.station_open &&
    window.__kwtycoon_ocpp_ports?.length && document.querySelector('#game-launch')?.hidden, id)
  const read = () => frame.evaluate(() => {
    const { elements, ...state } = window.__kwtycoon_bridge
    return { ...state, receipt: window.receipt, buttons: Object.keys(elements),
      cabinets: new Set(window.__kwtycoon_ocpp_ports.map(p => p.charge_point_id)).size,
      retained: typeof window.kwSiteOpening !== 'undefined' }
  })
  const s = await read()
  assert.equal(s.speed, 'RealTime')
  assert.equal(s.day_number, 1)
  assert.ok(s.perspective && !s.hud_hidden && !s.retained)
  assert.equal(s.cabinets, s.receipt.units, id + ' cabinet count')
  assert.equal(s.active_sessions, s.receipt.active, id + ' connected vehicles')
  for (const control of ['Button_Manage station', 'Button_Hero', 'Button_Change traffic',
    'SpeedButton_RealTime', 'SpeedButton_Normal', 'SpeedButton_Fast']) {
    assert.ok(s.buttons.includes(control), control)
  }
  const until = (field, value) => frame.waitForFunction(
    ([key, value]) => window.__kwtycoon_bridge[key] === value, [field, value])
  const click = async key => {
    await frame.waitForFunction(k => window.__kwtycoon_bridge.elements[k]?.width > 0, key)
    // UI labels can appear a frame before their final layout.
    await frame.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))
    const r = await frame.evaluate(k => window.__kwtycoon_bridge.elements[k], key)
    const origin = await iframe.boundingBox()
    await page.mouse.click(origin.x + r.x + r.width / 2, origin.y + r.y + r.height / 2, { delay: 110 })
  }
  return { frame, read, click, until, s }
}

test('the full depot runs on active seconds and the player owns the simulation', async t => {
  const page = await visit(t)
  await page.locator('[data-id="depot"] .visit').click()
  const { frame, read, click, until, s } = await playing(page, 'depot')
  assert.equal(s.traffic, 'low')
  assert.equal(s.cabinets, 20)
  assert.equal(s.active_sessions, 19)
  assert.equal(s.drive_bys, 0)
  assert.equal(s.site_kw, 1555)
  await frame.waitForFunction(start => window.__kwtycoon_bridge.game_time - start >= 3, s.game_time)
  const after = await read()
  const expected = s.site_kw * (after.game_time - s.game_time) / 3600
  assert.ok(Math.abs(after.active_kwh - s.active_kwh - expected) < 0.03)
  await click('StartDayButton')
  await until('speed', 'Paused')
  const paused = await read()
  for (const level of ['medium', 'high', 'off', 'low']) {
    await click('Button_Change traffic')
    await until('traffic', level)
  }
  assert.equal((await read()).active_kwh, paused.active_kwh)
  await click('SpeedButton_RealTime')
  await until('speed', 'RealTime')
  // A second message must not rewind the player or replace the site.
  await page.evaluate(() => {
    const frame = document.querySelector('iframe')
    frame.contentWindow.postMessage({ type: 'kwt:open', site: {
      location: { id: 'wrong', party_id: 'ABC', country_code: 'CA', evses: [] }, sessions: [],
    } }, new URL(frame.src).origin)
  })
  await frame.waitForFunction(time => window.__kwtycoon_bridge.game_time > time + 1, paused.game_time)
  assert.equal((await read()).active_sessions, 19)
  await click('SpeedButton_Normal')
  await until('speed', 'Normal')
  await page.locator('#restart').click()
  const restarted = await playing(page, 'depot')
  assert.ok(Date.parse(restarted.s.receipt.first) > Date.parse(s.receipt.first))
  await page.locator('#back').click()
  assert.equal(await page.locator('iframe').count(), 0)
})

test('one site at a time, all authored layouts, and refresh with Off', async t => {
  const page = await visit(t)
  await page.selectOption('#traffic', 'off')
  await page.locator('[data-id="depot"] .visit').click()
  const first = await playing(page, 'depot')
  assert.equal(first.s.traffic, 'off')
  await page.reload()
  const fresh = await playing(page, 'depot')
  assert.ok(Date.parse(fresh.s.receipt.first) > Date.parse(first.s.receipt.first))
  for (const site of sites.slice(1)) {
    await page.selectOption('#switch', site.id)
    const { s } = await playing(page, site.id)
    assert.equal(s.traffic, 'off')
    assert.ok(s.site_kw > 0)
    assert.equal(s.drive_bys, 0)
    t.diagnostic(site.id + ' · ' + s.cabinets + ' cabinets · ' + s.active_sessions + ' charging · ' + s.site_kw + ' kW')
  }
})

test('Mallard can open the main breaker and watch every seeded driver leave', async t => {
  const page = await visit(t)
  await page.selectOption('#traffic', 'off')
  await page.locator('[data-id="depot"] .visit').click()
  const { frame, s, click, until, read } = await playing(page, 'depot')
  assert.equal(s.drivers, 19)
  await frame.locator('canvas').first().focus()
  await page.keyboard.press('j')
  await until('speed', 'Service')
  for (const name of ['Repair as Mallard', 'Stop bookings', 'Place barriers', 'Go to panel',
    'Open panel door', 'Main   ·   All bays', 'Switch off all bays']) {
    await click('Button_' + name)
  }
  await until('active_sessions', 0)
  await until('site_kw', 0)
  await click('Button_Lot view')
  await until('drivers', 0)
  assert.equal((await read()).drive_bys, 0)
})
