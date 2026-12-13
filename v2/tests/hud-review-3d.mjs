// Comparable stills from the shipping UI. Keep this separate from the
// moving, two-player handoff in hud-3d so each job has its own time budget.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { test } from 'node:test'
import { button, click, feedback, key, mesa, paint, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'
import { cabinet, firstStreet } from './first-street.mjs'
import { prepareReview, writeReview } from './hud-report.mjs'

const sizes = [{ width: 1280, height: 720 }, { width: 844, height: 450 }]
const panels = ['Garage', 'Operations', 'Reports', 'Running costs', 'Pricing', 'Power controls']

async function examine(page, role, size, out, report) {
  const { width, height } = size
  const compact = width < 1000
  const select = name => compact ? tap(page, name) : button(page, name)
  const solo = role === 'solo'
  await page.bringToFront()
  await page.setViewportSize(size)
  await paint(page)
  await key(page, 'Home')
  await shown(page, 'Find hero')
  const start = await state(page)
  assert.equal(start.drivers, 0)
  assert.equal(start.day_number, 1)
  assert.equal(Math.floor(start.game_time), 0)
  assert.equal(start.perspective, true)
  assert.deepEqual(Object.keys(start.elements).filter(k => k.startsWith('Cabinet_')), [cabinet])
  await shown(page, 'Release control', role === 'controller')
  await shown(page, 'Network owner', !solo)
  async function record(panel) {
    await page.mouse.move(0, 0)
    await paint(page)
    const b = await state(page)
    assert.equal(b.cash, start.cash)
    assert.equal(b.app_state, 'Playing')
    assert.equal(b.viewed_site_id, start.viewed_site_id)
    assert.equal(b.day_number, start.day_number)
    assert.equal(b.game_time, start.game_time)
    assert.equal(b.drivers, 0)
    if (report.length) assert.deepEqual(b.weather, report[0].weather)
    const name = [role, width + 'x' + height, panel].join('-')
    if (out) await page.screenshot({ path: join(out, name + '.png') })
    report.push({ name, role, width, height, panel, day: b.day_number, seconds: b.game_time,
      cash: b.cash, weather: b.weather, site: b.viewed_site_id, speed: b.speed,
      feedback: panel === 'feedback' ? b.feedback : null })
  }

  await record('dock')
  await click(page, cabinet, compact)
  await shown(page, 'Close inspector')
  await record('inspector')
  await select('Close inspector')
  await shown(page, 'Close inspector', false)
  await select('Notifications')
  await shown(page, 'Achievements')
  await record('history')
  await key(page, 'Escape')
  await select('Manage station')
  await shown(page, 'Close Manage')
  await record('manage')
  for (const panel of panels) {
    await select(panel)
    if (solo && panel === 'Garage') {
      // Before opening, solo offers hands-on work. Connected Garage
      // shows the shared crew and the queue instead.
      await shown(page, 'Back to station')
      // The button appears before the camera reaches the cabinet. The
      // camera in garage/stage.rs advances at most 100 ms per rendered
      // frame. A wall-clock delay can expire in just two software frames.
      await page.evaluate(async () => {
        let previous = performance.now()
        for (let motion = 0; motion < 2000;) {
          const now = await new Promise(resolve => requestAnimationFrame(resolve))
          motion += Math.min(100, Math.max(0, now - previous))
          previous = now
        }
      })
      await record('garage')
      await select('Back to station')
      await shown(page, 'Back to station', false)
      await select('Manage station')
      continue
    }
    await shown(page, 'Back to Manage')
    await record(panel.toLowerCase().replaceAll(' ', '-'))
    if (panel === 'Power controls') {
      // No upgrades owned in either fixture. A locked press must explain
      // itself and leave cash, the host clock and the underlying site alone.
      await select('Increase PowerDensity')
      await feedback(page, 'Requires Advanced Power Management')
      await record('feedback')
      await select('Close station panel')
    } else {
      await select('Back to Manage')
    }
  }
  await shown(page, 'Close station panel', false)
  await page.waitForFunction(() => !window.__kwtycoon_bridge.feedback)
}

test('compare the same First Street station in all roles and window sizes', {
  timeout: mesa ? 1_200_000 : 360_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'hud-review', viewport: sizes[0] })
  const out = process.env.KWT_HUD_CAPTURES && join(process.env.KWT_HUD_CAPTURES, 'review')
  const browser = app.ctx.browser()
  const engine = browser.browserType().name()
  const baseline = process.env.KWT_HUD_BASELINES && join(process.env.KWT_HUD_BASELINES, engine, 'hud', 'review')
  if (baseline) assert.ok(out, 'Set KWT_HUD_CAPTURES for comparison output')
  if (out) await prepareReview(out, baseline)
  const captures = []
  for (const role of ['solo', 'controller', 'observer']) {
    const page = role === 'solo' ? await firstStreet(app) : await app.join()
    // The first usable lot predates the optional street and trees. Wait
    // behind their decode queue once, with no fixed delay or host ticks.
    await page.bringToFront()
    await page.evaluate(async () => {
      await window.whenStationVisible()
      await window.nextAssetFrame()
    })
    await paint(page)
    await page.evaluate(() => window.nextAssetFrame())
    for (const size of sizes) {
      await examine(page, role, size, out, captures)
      t.diagnostic(role + ' ' + size.width + ' × ' + size.height + ' complete')
    }
    if (role === 'solo') await page.close()
  }
  assert.equal(new Set(captures.map(record => record.name)).size, 3 * sizes.length * (5 + panels.length))
  assert.deepEqual(app.writes, [])
  app.check()
  if (out) {
    const report = { engine, version: browser.version(),
      mesa, deviceScaleFactor: await app.tabs[0].evaluate(() => devicePixelRatio), captures }
    if (process.env.KWT_GAME_DIST) {
      const root = dirname(process.env.KWT_GAME_DIST)
      report.build = JSON.parse(await readFile(join(root, 'kwt-web-release.json'), 'utf8')).packages
    }
    await writeReview(out, report, baseline)
  }
})

