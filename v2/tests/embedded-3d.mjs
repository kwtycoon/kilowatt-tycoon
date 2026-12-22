// Exercise the installed private host over loopback. No direct Wasm calls
// from the test. Player input and the example page drive the connection.
import assert from 'node:assert/strict'
import { installHost } from './installed-host.mjs'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { button, click, embeddedTab, feedback, gameContext, mesa, shown, state } from './game-page.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const game = resolve(root, process.env.KWT_GAME_DIST ?? 'target/kwt-game-web')

const options = { timeout: mesa ? 1_200_000 : 360_000 }
test('installed host connects two game tabs and handles a lost response', options, t => exercise(t))
if (process.env.KWT_NATIVE_HOST) {
  test('native Rust company connects two game tabs and handles a lost response', options,
    t => exercise(t, process.env.KWT_NATIVE_HOST))
}
if (process.env.KWT_JAVA_HOST) {
  test('Java Wasm company connects two game tabs and handles a lost response', options,
    t => exercise(t, process.env.KWT_JAVA_HOST))
}

async function exercise(t, executable) {
  // Node runs after hooks in registration order. Capture and close the
  // tabs before the HTTP host goes away or teardown will fake a disconnect.
  const errors = []
  const ctx = await gameContext(t, {
    viewport: { width: 1280, height: 720 }, reducedMotion: 'reduce',
  }, () => errors.forEach(error => t.diagnostic(error)))
  const host = installHost(t, root)
  const load = name => import(pathToFileURL(join(host, 'examples', name + '.mjs')))
  const server = executable
    ? await (await load('native')).serveNative(game, executable)
    : await (await load('serve')).serve(game)
  t.after(() => server.close())
  const url = 'http://127.0.0.1:' + server.address().port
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
  const a = await embeddedTab(ctx, url, errors)
  const b = await embeddedTab(ctx, url, errors)
  await shown(a, 'Release control')
  await shown(b, 'Release control', false)
  if (executable) {
    // The pipe examples supply their own network with nonconsecutive IDs.
    assert.equal((await state(a)).viewed_site_id, 23)
    await button(b, 'Choose station')
    await click(b, 'VisitSite_41')
    await b.waitForFunction(() => window.__kwtycoon_bridge.viewed_site_id === 41)
    assert.equal((await state(a)).viewed_site_id, 23)
  }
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
  if (executable) {
    const { command } = writes[0].batch.requests[0].intent
    assert.equal(command.network_id, 'native')
    assert.equal(command.site, 23)
  }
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
}
