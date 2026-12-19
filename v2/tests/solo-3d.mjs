// Enter the same production game as a new solo player. Keep this short
// enough to run alongside the installed two-tab smoke test on every PR.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, click, gameContext, mesa, shown, state } from './game-page.mjs'

test('solo Manage applies a price and shows the result', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const errors = []
  const ctx = await gameContext(t, {
    viewport: { width: 1280, height: 720 }, reducedMotion: 'reduce',
  }, () => errors.forEach(error => t.diagnostic(error)))
  const page = await ctx.newPage()
  page.on('pageerror', e => errors.push(e.message))
  page.on('console', m => {
    if (/panicked|unreachable|Tried inserting the resource/.test(m.text())) errors.push(m.text())
  })
  const url = new URL(process.env.KWT_GAME_URL ?? 'http://127.0.0.1:8080/')
  url.searchParams.set('mute', '1')
  url.hash = 'play'
  await page.goto(url.href, { waitUntil: 'domcontentloaded' })
  await page.locator('#game-launch').waitFor({ state: 'hidden' })
  await click(page, 'NextButton')
  await click(page, 'StartButton')
  await click(page, 'TutorialSkipButton')
  await page.waitForFunction(() => {
    const b = window.__kwtycoon_bridge
    return b?.app_state === 'Playing' && b.perspective && !b.tutorial_step
  })
  await shown(page, 'Network control', false)
  await button(page, 'Manage station')
  await button(page, 'Pricing')
  await button(page, 'Increase EnergyPrice')
  await page.waitForFunction(() => /Price per kWh.*Applied/.test(window.__kwtycoon_bridge.feedback))
  assert.ok(!(await state(page)).notices.includes('Price per kWh'))
  await button(page, 'Close station panel')
  await shown(page, 'Increase EnergyPrice', false)
  assert.deepEqual(errors, [])
})
