// Run against the Trunk game with KWT_GAME_URL=http://127.0.0.1:8795/.
// All navigation goes through ordinary player input or a public fixture URL.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { chromium } from 'playwright'
import sharp from 'sharp'
import { layouts } from '../../assets/js/site/projection.js'

const base = new URL(process.env.KWT_GAME_URL ?? 'http://127.0.0.1:8080/')
base.searchParams.set('mute', '1')

async function game(t, fragment, viewport = { width: 1600, height: 900 }) {
  const browser = await chromium.launch({
    args: ['--enable-webgl', '--mute-audio', ...(process.platform === 'darwin'
      ? ['--use-gl=angle', '--use-angle=metal', '--enable-gpu']
      : ['--enable-unsafe-swiftshader'])],
  })
  t.after(() => browser.close())
  const page = await browser.newPage({ viewport })
  page.setDefaultTimeout(60_000)
  const errors = []
  page.on('pageerror', e => errors.push(e.message))
  page.on('response', r => {
    if (r.status() >= 400 && r.url().includes('/live/locations/')) errors.push(r.url())
  })
  page.on('console', m => {
    if (/panicked|No bay for|Could not fit/.test(m.text())) errors.push(m.text())
  })
  t.after(() => assert.deepEqual(errors, []))
  const url = new URL(base)
  url.hash = fragment
  await page.goto(url.href)
  return page
}

async function press(page, name) {
  const key = 'Button_' + name
  await page.waitForFunction(k => window.__kwtycoon_bridge?.elements[k]?.width > 0, key)
  await page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))
  const box = await page.evaluate(k => window.__kwtycoon_bridge.elements[k], key)
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2, { delay: 110 })
}

async function checkShift(page, count) {
  await page.waitForFunction(n => {
    const b = window.__kwtycoon_bridge
    return b?.station_open && b.site_kw > 0 && b.elements.SpeedButton_RealTime?.width > 0 &&
      b.elements['Button_Change traffic']?.width > 0 && document.querySelector('#game-launch').hidden &&
      new Set(window.__kwtycoon_ocpp_ports?.map(p => p.charge_point_id)).size === n
  }, count)
  const b = await page.evaluate(() => window.__kwtycoon_bridge)
  assert.equal(b.speed, 'RealTime')
  assert.equal(b.num_owned_sites, 1)
  assert.ok(b.perspective && b.active_sessions > 0)
  assert.ok(!b.elements['Button_Explore sites'])
  return b
}

test('each card starts a playable shift and returns to the same company menu', async t => {
  const page = await game(t, 'play')
  // An untouched launcher opens the full menu on its own, even on a warm cache.
  await page.waitForFunction(() => document.querySelector('#game-launch').hidden)
  const saves = () => page.evaluate(() => Object.entries(localStorage)
    .filter(([key]) => /kwtycoon\.(company|weekly)/.test(key)).sort())
  const initial = await saves()
  for (const site of layouts) {
    await press(page, 'Explore sites')
    const cards = ['Back', ...layouts.map(l => l.name)]
    await page.waitForFunction(names => names.every(name => {
      const r = window.__kwtycoon_bridge.elements['Button_' + name]
      return r && r.width > 0 && r.y >= 0 && r.y + r.height <= innerHeight
    }), cards)
    if (process.env.KWT_EXPLORE_SCREEN && site === layouts[0]) {
      await page.waitForTimeout(1100)
      await page.screenshot({ path: process.env.KWT_EXPLORE_SCREEN })
    }
    await press(page, site.name)
    const b = await checkShift(page, site.sample)
    t.diagnostic(site.name + ' · ' + site.sample + ' chargers · ' + b.active_sessions + ' charging')
    await page.locator('canvas').first().focus()
    await page.keyboard.press('Escape')
    await press(page, 'Company menu')
    await press(page, 'Leave shift')
    await page.waitForFunction(() => window.__kwtycoon_bridge.elements['Button_Explore sites']?.width > 0)
    assert.deepEqual(await saves(), initial)
  }
})

test('a Helsinki link opens an expanded street directly in the game', async t => {
  const site = { country_code: 'FI', party_id: 'KWT', id: 'HEL', name: 'Helsinki', parking_type: 'ON_STREET',
    evses: Array.from({ length: 9 }, (_, i) => ({
      uid: 'AC-' + i, status: i === 8 ? 'CHARGING' : 'AVAILABLE',
      connectors: [{ id: '1', standard: 'IEC_62196_T2', power_type: 'AC_3_PHASE', max_electric_power: 11000 }],
    })) }
  const page = await game(t, new URLSearchParams({ site: JSON.stringify(site) }))
  const b = await checkShift(page, 9)
  assert.equal(b.active_sessions, 1)
  assert.ok(b.site_kw <= 11.01)
})

test('a powered charger has a readable LCD, card reader and idle video pedestal', async t => {
  // A fixed six-bay lot keeps the leftmost 100 kW unit free and facing
  // the camera. Loading the atlas alone did not catch the white WebGL LCD.
  const site = { country_code: 'CA', party_id: 'KWT', id: 'STATION', name: 'First Street Station',
    parking_type: 'PARKING_LOT',
    evses: ['AVAILABLE', 'AVAILABLE', 'OUTOFORDER', 'CHARGING', 'INOPERATIVE', 'AVAILABLE']
      .map((status, i) => ({ uid: 'Bay-' + (i + 1), status, connectors: [{
        id: '1', standard: i ? 'IEC_62196_T1_COMBO' : 'IEC_62196_T1',
        power_type: i ? 'DC' : 'AC_1_PHASE', max_electric_power: i ? 100000 : 11000,
      }] })),
  }
  const page = await game(t, new URLSearchParams({ site: JSON.stringify(site) }), { width: 1440, height: 900 })
  await checkShift(page, 6)
  // Sample inside the bezels. Both a dark glass rectangle and a blown-out
  // white backlight fail, without relying on exact pixels or tone mapping.
  async function checkInk(label, x, y, width, height) {
    const shot = await page.screenshot({ clip: { x, y, width, height } })
    const pixels = await sharp(shot).greyscale().raw().toBuffer()
    pixels.sort()
    const dark = pixels[Math.floor(pixels.length * 0.10)]
    const light = pixels[Math.floor(pixels.length * 0.98)]
    assert.ok(light - dark > 48, `${label} has no readable content (${dark}–${light})`)
  }
  await page.waitForTimeout(1800)
  await checkInk('Idle kiosk', 173, 465, 21, 23)
  await page.mouse.click(238, 483, { delay: 140 })
  await press(page, 'Meter view')
  await page.waitForTimeout(1100)
  await checkInk('Ready', 360, 484, 232, 166)
  await checkInk('Card reader', 683, 481, 58, 67)
})
