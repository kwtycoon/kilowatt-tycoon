// Start at the shipping public page. A failed engine download must not
// claim a player seat or reset the company when the player retries.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, key, mesa, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'
import { observe } from './company-page.mjs'

test('tour, public share link and startup retry return to the running company', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'retry-opening' })
  app.step()
  const owner = await app.join()
  const page = await app.ctx.newPage()
  // Capture what would be shared locally. No operating system share
  // sheet, clipboard or third party is involved.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'share', { value: async ({ url }) => { window.shareURL = url } })
  })
  await page.goto(app.origin + '/?mute=1&source=private')
  const current = id => page.locator('#tour-' + id + '[aria-current=true]').waitFor()
  await current('street')
  await page.locator('#tour-street').focus()
  await page.keyboard.press('ArrowRight')
  await current('marina')
  await page.locator('#next-stop').click()
  await current('depot')
  await page.locator('#tour-marina').tap()
  await current('marina')
  await page.locator('#splash-page').evaluate(el => {
    const finger = x => new Touch({ identifier: 0, target: el, clientX: x, clientY: 200 })
    el.dispatchEvent(new TouchEvent('touchstart', { touches: [finger(100)] }))
    el.dispatchEvent(new TouchEvent('touchend', { changedTouches: [finger(300)] }))
  })
  await current('street')
  await page.locator('#share-game').click()
  const shared = await page.evaluate(() => window.shareURL)
  assert.equal(shared, await page.locator('link[rel=canonical]').getAttribute('href'))
  assert.equal(new URL(shared).search, '')

  // Record when the browser sends the request, even if a long frame
  // prevents the test process from observing it until much later.
  await page.addInitScript(() => performance.setResourceTimingBufferSize(4096))
  let broken = true
  let downloads = 0
  await page.route(/\.wasm(?:\.gz)?$/, route => {
    downloads++
    return broken ? route.abort() : route.continue()
  })
  await page.goto(app.origin + '/?network&mute=1', { waitUntil: 'domcontentloaded' })
  const retry = page.locator('#launch-retry')
  await retry.waitFor({ timeout: 45_000 })
  assert.ok(downloads > 0)
  assert.equal(await page.locator('#game-launch .alternate-view').isVisible(), false)
  await shown(owner, 'Release control')
  const before = await app.advance(30)
  broken = false
  await retry.click()
  await observe(page, before)
  const timing = await page.evaluate(() => ({
    ready: performance.getEntriesByName('kw-engine-ready', 'mark')[0]?.startTime,
    joins: performance.getEntriesByName(location.origin + '/join', 'resource').map(r => r.startTime),
  }))
  assert.equal(timing.joins.length, 1)
  assert.ok(timing.joins[0] >= timing.ready, 'the tab acquired a grant while the engine was loading')
  await shown(page, 'Network control')
  await shown(page, 'Release control', false)
  await shown(owner, 'Release control')
  assert.equal((await state(page)).cash, before.company.game.cash)
  assert.equal(await page.evaluate(() => localStorage.getItem('kwtycoon.company.a')), null)
  // The reloaded tab receives a fresh grant only through the normal handoff.
  await tap(page, 'Network control')
  await shown(owner, 'Network control')
  await button(owner, 'Network control')
  await shown(page, 'Release control')
  await key(page, 'F6')
  assert.ok((await state(page)).perspective)
  assert.deepEqual(app.writes, [])
  app.check()
})

test('camera, follow and portraits stay local and a tap through a hidden HUD is consumed', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, {
    networkId: 'cameras', layout: 'Express', nowMs: Date.parse('2027-05-02T12:00:00Z'),
  })
  app.sdk.configureScenario(app.company, {
    arrivals: ['near', 'far'].map((visit, i) => ({
      location: 24, tick: 2 + 30 * i, visit, energy_kwh: 2, patience: 'high',
      vehicle: 'sedan', inlet: 'Ccs1',
    })),
  })
  await app.advance(180)
  const owner = await app.join()
  const viewer = await app.join()
  const photo = hidden => viewer.waitForFunction(hidden =>
    window.__kwtycoon_bridge.hud_hidden === hidden, hidden)
  const open = await state(viewer)
  assert.equal(open.drivers, 2)
  await shown(viewer, 'Find hero')
  await tap(viewer, 'Camera')
  await shown(viewer, 'Switch to 2D', false)
  for (const name of ['Orbit left', 'Orbit right', 'Zoom in', 'Zoom out', 'Charging row']) {
    await tap(viewer, name)
  }
  for (const name of ['Neighborhood', 'Fit station']) {
    await tap(viewer, 'Camera')
    await tap(viewer, name)
    await shown(viewer, 'Fit station', false)
  }
  await key(viewer, 'f')
  await shown(viewer, 'Stop')
  await tap(viewer, 'Next')
  await key(viewer, 'n')
  await shown(owner, 'Follow')
  await tap(viewer, 'Stop')
  await shown(viewer, 'Follow')
  const manage = (await state(viewer)).elements['Button_Manage station']
  await key(viewer, 'F8')
  await photo(true)
  assert.equal((await state(owner)).hud_hidden, false)
  await viewer.touchscreen.tap(manage.x + manage.width / 2, manage.y + manage.height / 2)
  await photo(false)
  await shown(viewer, 'Close Manage', false)
  await tap(viewer, 'Camera')
  await tap(viewer, 'Hero view')
  await tap(viewer, 'Hero portrait')
  await photo(true)
  await key(viewer, 'c')
  await photo(true)
  await key(viewer, 'Escape')
  await photo(false)
  await tap(viewer, 'Back to map')
  await shown(viewer, 'Find hero')
  for (const code of ['F3', 'F4', 'F5', 'F6', 'F9', 'F9']) await key(viewer, code)
  const after = await state(viewer)
  assert.equal(after.sound, open.sound)
  assert.ok(after.perspective)
  assert.equal(after.app_state, 'Playing')
  assert.equal(after.selected_build_tool, null)
  assert.equal(after.cash, open.cash)
  assert.deepEqual(app.writes, [])
  app.check()
})
