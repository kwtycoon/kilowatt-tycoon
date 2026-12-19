// Exercise the installed private host over loopback. No direct Wasm calls
// from the test. Player input and the example page drive the connection.
import assert from 'node:assert/strict'
import { installHost } from './installed-host.mjs'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { button, feedback, gameContext, mesa, shown, state } from './game-page.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const game = resolve(root, process.env.KWT_GAME_DIST ?? 'target/kwt-game-web')

test('installed host connects two game tabs and handles a lost response', {
  timeout: mesa ? 1_200_000 : 360_000,
}, async t => {
  const host = installHost(t, root)
  const { serve } = await import(pathToFileURL(join(host, 'examples/serve.mjs')))
  const server = await serve(game)
  t.after(() => server.close())
  const url = 'http://127.0.0.1:' + server.address().port
  const errors = []
  const ctx = await gameContext(t, {
    viewport: { width: 1280, height: 720 }, reducedMotion: 'reduce',
  }, () => errors.forEach(error => t.diagnostic(error)))
  // One router for the lifetime of both tabs. Replacing a page route
  // with a context route during a poll can handle the same request twice.
  const writes = []
  let loseReplyOn
  await ctx.route('**/*', async route => {
    const request = route.request()
    const target = new URL(request.url())
    if (target.origin !== url) return route.abort()
    if (!loseReplyOn || target.pathname !== '/poll' || request.frame().page() !== loseReplyOn) {
      return route.continue()
    }
    const { batch } = request.postDataJSON()
    if (!batch) return route.continue()
    const response = await route.fetch()
    const { replies } = await response.json()
    writes.push({ batch, replies })
    if (writes.length === 1) return route.abort('failed')
    await route.fulfill({ response })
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

  loseReplyOn = a
  await price(a)
  await feedback(a, 'Price per kWh')
  await button(a, 'Close station panel')
  assert.equal(writes.length, 2)
  assert.deepEqual(writes[0], writes[1])
  assert.deepEqual(writes[0].replies.map(reply => reply.request), writes[0].batch.requests.map(entry => entry.id))
  assert.equal(writes[0].replies[0].outcome.status, 'applied')
  loseReplyOn = undefined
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
