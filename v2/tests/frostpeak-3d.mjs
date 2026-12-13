// Run against the real Trunk game. Exercise the same input paths a player
// uses and read the existing HUD bridge. No game state is injected.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { gameContext, mesa } from './game-page.mjs'

const base = new URL(process.env.FROSTPEAK_URL || 'http://127.0.0.1:8080/')
const cases = [
  { mode: '1', width: 1280, height: 720 },
  { mode: 'film', width: 1440, height: 900 },
  { mode: 'takeoff', width: 844, height: 390, touch: true },
]

for (const { mode, width, height, touch } of cases) {
  test(
    `Frostpeak ${mode}, ${touch ? 'touch' : 'mouse'} ${width} × ${height}`,
    { timeout: mesa ? 480_000 : 200_000 },
    async (t) => {
      const dpr = touch ? 2 : 1
      // The browser's device-pixel-content-box must match the emulated DPR
      // or Winit gets CSS coordinates on a half-sized drawing buffer.
      const context = await gameContext(t, {
        viewport: { width, height },
        deviceScaleFactor: dpr,
        hasTouch: !!touch,
      })
      const page = await context.newPage()
      const url = new URL(base)
      url.searchParams.set('mute', '1')
      url.searchParams.set('frostpeak', mode)
      if (touch) url.searchParams.set('lang', 'fr-CA')
      url.hash = 'play'
      const errors = []
      const crests = new Set()
      page.on('pageerror', (e) => errors.push(e.message))
      page.on('requestfailed', (r) => {
        if (r.url().startsWith(url.origin + '/')) errors.push(r.url() + ' ' + r.failure()?.errorText)
      })
      page.on('response', (r) => {
        if (r.status() >= 400 && r.url().startsWith(url.origin + '/')) errors.push(r.status() + ' ' + r.url())
        const patch = new URL(r.url()).pathname.match(/\/operators\/duck-(.+)\.jpg$/)
        if (r.ok() && patch) crests.add(patch[1])
      })
      page.on('console', (m) => {
        if (/panicked at|shader compilation failed|error in system|failed to load asset/i.test(m.text())) {
          errors.push(m.text())
        }
      })
      if (url.protocol === 'http:') {
        await page.route('https://**/*', route => route.abort())
      }
      const tap = (x, y) => (touch ? page.touchscreen.tap(x, y) : page.mouse.click(x, y))
      const state = () => page.evaluate(() => window.__kwtycoon_bridge)
      const picture = async () => {
        await tap(width / 2, height / 2)
        await page.waitForFunction(() => !!window.__kwtycoon_bridge.elements.Button_FrostpeakPlay)
      }
      const button = async (key) => {
        const rect = (await state()).elements[key]
        assert.ok(rect, 'missing ' + key)
        const rehearsal = key.startsWith('Button_Frostpeak')
        if (rehearsal) assert.ok(rect.height >= 44, 'small touch target')
        // Rehearsal nodes are local to the matted camera, game nodes are full-screen.
        const inset = rehearsal ? Math.max(0, width / 2 - height) : 0
        await tap(inset + rect.x + rect.width / 2, rect.y + rect.height / 2)
      }

      await page.goto(url.href, { waitUntil: 'domcontentloaded' })
      // The preview owns a temporary company. Don't offer the player's save
      // or operator picker, even while the engine is still downloading.
      assert.equal(await page.locator('#launch-choice').evaluate((form) => form.hidden), true)
      await page.waitForFunction(
        (rehearsal) => {
          const b = window.__kwtycoon_bridge
          return (
            b?.app_state === 'Playing' &&
            document.querySelector('#game-launch').hidden &&
            b.perspective &&
            b.hud_hidden === rehearsal &&
            b.num_owned_sites === 1
          )
        },
        mode !== '1',
        // The rehearsal waits for all six models and the moving doors.
        // Software WebGL uploads them across several rendered frames each.
        { timeout: mesa ? 300_000 : 100_000 }
      )
      assert.deepEqual(
        await page.evaluate(() => {
          const canvas = document.querySelector('canvas')
          return [canvas.width, canvas.height]
        }),
        [width * dpr, height * dpr]
      )

      const before = await state()
      if (mode !== '1') {
        await picture()
        await button('Button_FrostpeakReplay')
        await page.waitForFunction(() => !window.__kwtycoon_bridge.elements.Button_FrostpeakPlay)
        assert.equal((await state()).hud_hidden, true)
        if (touch) {
          await picture()
          await button('Button_FrostpeakPlay')
        } else {
          await page.keyboard.press('Space')
          await page.keyboard.press('Shift+ArrowLeft')
          await page.keyboard.press('Escape')
        }
      }
      await page.waitForFunction(() => {
        const b = window.__kwtycoon_bridge
        return !b.hud_hidden && b.elements.StartDayButton?.width > 0
      })
      const opened = await state()
      assert.equal(opened.cash, before.cash)
      assert.equal(opened.game_time, 8 * 3600)
      assert.equal(opened.sessions_completed, 0)
      assert.equal(opened.energy_kwh, 0)
      assert.equal(opened.active_kwh, 0)
      await button('StartDayButton')
      // The desktop speed controls are already visible before opening.
      // Wait for Start to take effect before sending another press.
      await page.waitForFunction(start => {
        const b = window.__kwtycoon_bridge
        return b.station_open && b.game_time > start && b.elements.SpeedButton_Fast?.width > 0
      }, opened.game_time, { timeout: 60_000 })
      await button('SpeedButton_Fast')
      // Give the first driver time to park, charge and check out under the
      // same browser timeout as the other station checks.
      await page.waitForFunction(() => {
        const { energy_kwh, sessions_completed, speed } = window.__kwtycoon_bridge
        return speed === 'Fast' && sessions_completed > 0 && energy_kwh > 0
      })
      // Load just the visible badge. A normal day needs no film wardrobe.
      assert.deepEqual([...crests], mode === '1' ? [] : [touch ? 'fr-CA' : 'en'])
      assert.deepEqual(await page.evaluate(() => Object.keys(localStorage)), [])
      assert.deepEqual(errors, [])
    }
  )
}
