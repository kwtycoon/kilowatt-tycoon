import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { test } from 'node:test'

// Isolated from the Wasm tests on purpose. This service runs no simulation.
test('the asynchronous page transport uses the supplied backend without loading the Wasm guest', async t => {
  const guest = import.meta.resolve('@kwt/host')
  const hook = registerHooks({
    resolve(name, context, next) {
      const result = next(name, context)
      assert.notEqual(result.url, guest, 'the page loaded a second simulation')
      assert.ok(!result.url.endsWith('/kwt_host.js'), 'the page loaded generated Wasm bindings')
      return result
    },
  })
  t.after(() => hook.deregister())
  const { Layout } = await import('@kwt/host/contract')
  assert.equal(Layout.Express, 'Express')
  const { serve } = await import('@kwt/host/serve')
  mkdirSync('public')
  writeFileSync('public/index.html', '<head></head>kilowatt_tycoon-fixture TrunkApplicationStarted')
  const expected = { game: 'trial', interface: 7, tick_hz: 30, layout_revisions: { Custom: [1] } }
  const calls = []
  const host = {
    async compatibility() { return expected },
    async join() { calls.push('join'); return 'private' },
    async poll(token, now, request) {
      calls.push('poll')
      assert.equal(token, 'private')
      assert.ok(Number.isSafeInteger(now))
      if (calls.length === 2) throw new Error('failed opening frame')
      return { replies: [], control: { owner: 'Test' }, tick: request.tick }
    },
    async leave(token) {
      assert.equal(token, 'private')
      calls.push('leave')
    },
  }
  await assert.rejects(serve('public', { host: {} }), /Expected a player host/)
  const server = await serve('public', { host })
  t.after(() => server.close())
  const origin = 'http://127.0.0.1:' + server.address().port
  const post = (path, body, token = '') => fetch(origin + path, {
    method: 'POST', headers: { origin, 'content-type': 'application/json', 'x-tab': token },
    body: JSON.stringify(body),
  })
  assert.equal((await post('/join', { ...expected, game: 'old' })).status, 409)
  assert.deepEqual(calls, [])
  assert.equal((await post('/join', expected)).status, 400)
  assert.deepEqual(calls, ['join', 'poll', 'leave'])
  const { token, control } = await (await post('/join', expected)).json()
  assert.equal(control.owner, 'Test')
  assert.equal(token, 'private')
  assert.equal((await post('/poll', {})).status, 400)
  assert.equal((await (await post('/poll', { tick: 123 }, token)).json()).tick, 123)
  assert.equal((await post('/leave', {}, token)).status, 204)
  assert.deepEqual(calls.slice(3), ['join', 'poll', 'poll', 'leave'])
})
