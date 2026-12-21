import assert from 'node:assert/strict'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { registerHooks } from 'node:module'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'

// Acquiring a grant before the game can poll can exhaust the idle lease.
test('a loading tab waits for the engine before joining and can leave without a seat', async () => {
  const page = readFileSync(new URL('connect.js', import.meta.resolve('@kwt/host/serve')), 'utf8')
  for (const leaveEarly of [true, false]) {
    const ready = Promise.withResolvers()
    const paths = []
    const listeners = {}
    const game = {
      networkCompatibility: () => '{}', networkDisconnect() {}, networkControl() {},
    }
    const firstPoll = Promise.withResolvers()
    runInNewContext(page, {
      window: { wasmBindings: game, kwGameReady: ready.promise },
      location: { search: '?network' }, URLSearchParams, AbortSignal,
      addEventListener(name, fn) { listeners[name] = fn },
      setTimeout: () => firstPoll.resolve(), clearTimeout() {},
      async fetch(path) {
        paths.push(path)
        return path === '/join' ? Response.json({ token: 'current', replies: [] }) : new Response(null, { status: 204 })
      },
    })
    await new Promise(resolve => setImmediate(resolve))
    assert.deepEqual(paths, [])
    if (leaveEarly) listeners.pagehide()
    ready.resolve()
    await new Promise(resolve => setImmediate(resolve))
    if (leaveEarly) {
      assert.deepEqual(paths, [])
    } else {
      await firstPoll.promise
      assert.deepEqual(paths, ['/join'])
      listeners.pagehide()
      assert.deepEqual(paths, ['/join', '/leave'])
    }
  }
})

// Drive the installed page script one poll at a time. A slow first render
// can outlast the HTTP deadline before there is any player input to send.
test('a timed-out observation keeps its session for one retry', async () => {
  const page = readFileSync(new URL('connect.js', import.meta.resolve('@kwt/host/serve')), 'utf8')
  const first = Promise.withResolvers()
  const polls = []
  let reads = 0
  let disconnects = 0
  const game = {
    networkTakeIntents() { reads++ },
    networkSnapshot() {}, networkPresent() {}, networkControl() {},
    networkDisconnect() { disconnects++ },
  }
  runInNewContext(page, {
    window: { wasmBindings: game }, location: { search: '?network' }, URLSearchParams,
    AbortSignal, addEventListener() {}, setTimeout: fn => first.resolve(fn),
    async fetch(path, { headers, body }) {
      if (path === '/join') return Response.json({
        token: 'current', snapshot: JSON.stringify({ tick: 8, event_cursor: 5 }), replies: [],
      })
      if (path === '/leave') return new Response(null, { status: 204 })
      polls.push([path, headers['X-Tab'], body])
      if (polls.length === 2) return Response.json({ replies: [] })
      throw new DOMException('late response', polls.length === 1 ? 'AbortError' : 'TimeoutError')
    },
  })
  const poll = await first.promise
  await poll()
  assert.equal(disconnects, 0)
  assert.equal(reads, 1)
  const expected = ['/poll', 'current', JSON.stringify({ tick: 8, cursor: 5 })]
  assert.deepEqual(polls, [expected, expected])
  await poll()
  assert.equal(polls.length, 4, 'two consecutive timeouts exhaust the retry')
  assert.equal(disconnects, 1)
  assert.equal(reads, 2)
})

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
