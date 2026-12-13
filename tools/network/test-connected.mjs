// Copied by test-package.sh to a fresh consumer of the private archive.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { test } from 'node:test'
import { GameCompany, Host, OcpiCpo, OcppStation, ProtocolGroup, release_manifest, serve } from '@kwt/host/node'

const start = Date.parse('2027-12-31T23:59:59Z')
const batch = (revision, request, intent) => ({ revision, requests: [{ id: request, intent }] })
const price = {
  network_id: 'demo', site: 4, installation: 0,
  action: { kind: 'strategy', control: 'EnergyPrice', decrease: false },
}

test('one clock, individual grants, and incremental observations through UTC midnight', t => {
  const host = Host.demo(start)
  t.after(() => host.company.free())
  const a = host.join(start)
  const b = host.join(start)
  const poll = (tab, batch, view = {}) => host.poll(tab, start, { ...view, batch })
  const opening = poll(a)
  assert.equal(opening.resync, true)
  assert.equal(opening.control.yours, true)
  assert.equal(poll(b).control.yours, false)
  assert.throws(() => poll('unknown'), /Join again/)
  const first = JSON.parse(opening.snapshot)
  assert.equal(first.sites.length, 4)
  const view = { tick: first.tick, cursor: first.event_cursor }
  assert.equal(poll(a, null, view).snapshot, undefined)
  assert.equal(poll(b, batch(1, 1, { command: price })).replies[0].outcome.status, 'rejected')
  assert.equal(poll(b, batch(1, 2, { control: 'request' })).control.waiting, true)
  assert.equal(poll(a).control.requested_by, 'Player 2')
  const queued = batch(2, 2, { command: price })
  assert.equal(poll(a, batch(2, 1, { control: 'handoff' })).control.yours, false)
  assert.equal(poll(a, queued).replies[0].outcome.status, 'rejected')
  assert.equal(poll(b).control.yours, true)
  assert.equal(poll(b, batch(3, 3, { command: price })).replies[0].outcome.status, 'applied')
  assert.equal(poll(b, null, view).snapshot, undefined, 'commands must not advance the clock')
  host.wake(start + 3000)
  host.wake(start - 1)
  const later = poll(b, null, view)
  const frame = JSON.parse(later.snapshot)
  assert.equal(later.resync, false)
  assert.equal(frame.tick, 30)
  assert.equal(frame.transitions.after, first.event_cursor)
  assert.equal(frame.transitions.through, frame.event_cursor)
  assert.equal(frame.sites[3].price, 0.5)
  assert.equal(frame.sites[0].price, first.sites[0].price)
  assert.equal(poll(a, null, { tick: 0, cursor: 99999999 }).resync, true)
  assert.equal(poll(b, batch(3, 4, { control: 'release' })).control.owner, null)
  assert.equal(poll(a, batch(4, 3, { control: 'request' })).control.yours, true)
  host.leave(a)
  assert.throws(() => poll(a), /Join again/)
  assert.equal(poll(b).control.owner, null)
  host.wake(start + 121_000)
  assert.throws(() => host.poll(b, start + 121_000, {}), /Join again/)
})

test('a lost reply survives restore without replaying a price change or misrouting feedback', t => {
  let host = Host.demo(start)
  // Station checkpoints are available after the first scheduled tick.
  host.wake(start + 34)
  t.after(() => host.company.free())
  const a = host.join(start)
  const b = host.join(start)
  const send = (id, command) => host.poll(a, start, { batch: batch(1, id, { command }) })
  const first = send(1, price).replies
  assert.equal(first[0].outcome.status, 'applied')
  const saved = host.checkpoint()
  host.company.free()
  host = Host.restore(saved)
  host.wake(start + 100)
  const retry = send(1, price)
  assert.deepEqual(retry.replies, first)
  assert.equal(JSON.parse(retry.snapshot).sites[3].price, 0.5)
  assert.deepEqual(host.poll(b, start, {}).replies, [])
  assert.throws(() => send(1, { ...price, site: 2 }), /conflicting/)
  assert.equal(JSON.parse(send(2, price).snapshot).sites[3].price, 0.55)
  for (const [i, command] of [
    { ...price, network_id: 'elsewhere' }, { ...price, site: 999 },
    { ...price, installation: 5 },
  ].entries()) {
    assert.equal(send(3 + i, command).replies[0].outcome.status, 'rejected')
  }
  const firstEntry = { id: 7, intent: { command: price } }
  for (const malformed of [
    firstEntry, null, { id: 8 }, { id: 9, intent: { control: 'unknown' } },
    { id: 8, intent: { command: { network_id: 'demo', site: 1, operation: { kind: 'stop' } } } },
    { id: 10, intent: { control: 'release', command: price } },
  ]) {
    assert.throws(() => host.poll(a, start, {
      batch: { revision: 1, requests: [firstEntry, malformed] },
    }), /Invalid request/)
  }
  assert.throws(() => host.poll(a, start, {
    batch: { revision: 1, requests: [7], intents: [{ command: price }] },
  }), /Invalid request or batch/)
  // A malformed second request must leave the first unapplied.
  assert.equal(JSON.parse(host.poll(a, start, {}).snapshot).sites[3].price, 0.55)
  for (let i = 7; i < 70; i++) send(i, { ...price, network_id: 'elsewhere' })
  assert.throws(() => send(1, price), /Expired/)
  assert.equal(JSON.parse(host.poll(a, start, {}).snapshot).sites[3].price, 0.55)
})

test('a pending Stop keeps its original attempt, outcome and one receipt through two restarts', t => {
  let host = Host.demo(start)
  t.after(() => host.company.free())
  const token = host.join(start)
  const awake = seconds => host.wake(start + seconds * 1000)
  const recover = () => {
    const saved = host.checkpoint()
    host.company.free()
    host = Host.restore(saved)
  }
  let seconds = 0
  let frame
  let index = -1
  while (++seconds <= 90) {
    awake(seconds)
    frame = JSON.parse(host.poll(token, start + seconds * 1000, {}).snapshot)
    index = frame.sites[0].outlets.findIndex(o => o.charging && o.wh > 0)
    if (index >= 0) break
  }
  assert.notEqual(index, -1, 'missing active customer')
  const outlet = frame.sites[0].outlets[index]
  const { session, attempt } = outlet.contact
  const request = batch(1, 1, { command: {
    network_id: 'demo', site: 1, installation: frame.sites[0].installation,
    charger_id: outlet.charger_id,
    action: { kind: 'operate', input: { kind: 'stop', outlet: index, attempt: attempt.number } },
  } })
  const resend = () => host.poll(token, start + seconds * 1000, {
    tick: frame.tick, cursor: frame.event_cursor, batch: request,
  })
  const original = resend()
  assert.equal(original.snapshot, undefined)
  assert.equal(original.replies[0].outcome.status, 'pending')
  recover()
  assert.deepEqual(resend(), original)
  awake(++seconds)
  const settled = resend()
  assert.deepEqual(settled.replies, original.replies)
  const snapshot = JSON.parse(settled.snapshot)
  const sales = snapshot.transitions.events
    .map(e => e.event.charging_stopped)
    .filter(sale => sale && sale.reading.session.charger.location === 1 &&
      sale.reading.session.charger.serial === outlet.charger_id.serial)
  assert.equal(sales.length, 1)
  assert.deepEqual(sales[0].reading.attempt, attempt)
  assert.deepEqual(sales[0].reading.session, session)
  assert.equal(sales[0].remote, true)
  assert.equal(snapshot.sites[0].outlets[index].receipts, outlet.receipts + 1)
  recover()
  assert.deepEqual(resend().replies, original.replies)
  awake(++seconds)
  const after = JSON.parse(resend().snapshot)
  assert.equal(after.sites[0].outlets[index].receipts, outlet.receipts + 1)
})

test('the example serves only game files and accepts writes from a joined same-origin tab', async t => {
  mkdirSync('game', { recursive: true })
  writeFileSync('game/index.html', '<head></head>kilowatt_tycoon-fixture TrunkApplicationStarted')
  const server = await serve('game')
  t.after(() => server.close())
  const origin = 'http://127.0.0.1:' + server.address().port
  const { game, interface: revision, tick_hz, layout_revisions } = JSON.parse(release_manifest())
  const client = { game, interface: revision, tick_hz, layout_revisions }
  const post = (path, token = '', from = origin, body = path === '/join' ? client : {}) => fetch(origin + path, {
    method: 'POST', headers: { origin: from, 'X-Tab': token, 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  assert.match(await (await fetch(origin + '/?network')).text(), /connect\.js/)
  assert.match(await (await fetch(origin + '/connect.js')).text(), /networkTakeIntents/)
  for (const path of ['/wasm-host.mjs', '/kwt_host_bg.wasm', '/assets/..%2F..%2Fpackage.json']) {
    assert.equal((await fetch(origin + path)).status, 404)
  }
  assert.equal((await post('/join', '', 'https://other.invalid')).status, 403)
  assert.equal((await post('/poll', 'unknown')).status, 400)
  for (const [key, bad] of Object.entries({
    game: '0.1.0', interface: revision + 1, tick_hz: tick_hz + 1,
    layout_revisions: { ...layout_revisions, Express: [0] },
  })) {
    const response = await post('/join', '', origin, { ...client, [key]: bad })
    assert.equal(response.status, 409)
    assert.match(await response.text(), new RegExp('Incompatible ' + key))
  }
  const { token, control, resync } = await (await post('/join')).json()
  assert.equal(control.owner, 'Player 1', 'failed joins must not acquire a grant')
  assert.ok(resync && control.yours)
  assert.equal((await post('/poll', token)).status, 200)
  assert.equal((await post('/leave', token)).status, 204)
  assert.equal((await post('/poll', token)).status, 400)
})

test('an existing company shares the game endpoint, scheduler and recovery with the protocols', async t => {
  mkdirSync('embedded', { recursive: true })
  writeFileSync('embedded/index.html', '<head></head>kilowatt_tycoon-fixture TrunkApplicationStarted')
  const config = JSON.stringify([{ layout: 'Express', site: 23, seed: 37, arrivals_until: 0 }])
  const company = GameCompany.live('private', Date.now() - 2000, config)
  const stations = JSON.parse(company.equipment()).map(({ id }) =>
    new OcppStation(company, JSON.stringify(id), 'ocpp2.0.1'))
  const group = new ProtocolGroup(company, stations, new OcpiCpo(company, '{}'))
  const host = new Host(company)
  const server = await serve('embedded', { host })
  t.after(() => {
    if (server.listening) server.close()
    group.free()
  })
  const origin = 'http://127.0.0.1:' + server.address().port
  async function post(path, token = '', data = JSON.parse(release_manifest())) {
    const reply = await fetch(origin + path, {
      method: 'POST', headers: { origin, 'X-Tab': token, 'Content-Type': 'application/json' },
      body: JSON.stringify(data),
    })
    assert.equal(reply.status, 200)
    return reply.json()
  }
  const owner = await post('/join')
  const observer = await post('/join')
  const first = JSON.parse(owner.snapshot)
  assert.equal(first.network_id, 'private')
  assert.equal(first.tick, 0)
  assert.deepEqual(first.sites.map(s => s.id), [23])
  // Wait beyond the demo wake interval. The supplied clock must stay still.
  await new Promise(resolve => setTimeout(resolve, 250))
  assert.equal(JSON.parse((await post('/poll', observer.token, {})).snapshot).tick, 0)
  const submit = (command, id) => ({ batch: batch(owner.control.revision, id, { command }) })
  const command = { ...price, network_id: 'private', site: 23 }
  const request = submit(command, 2)
  const bad = await post('/poll', owner.token, submit(price, 1))
  assert.equal(bad.replies[0].outcome.status, 'rejected')
  const result = await post('/poll', owner.token, request)
  assert.equal(result.replies[0].outcome.status, 'applied')
  const seen = await post('/poll', observer.token, submit(command, 1))
  assert.equal(seen.replies[0].outcome.status, 'rejected')
  const early = host.playerState()
  const players = JSON.parse(early)
  assert.equal(players.version, JSON.parse(release_manifest()).checkpoints.players)
  const incompatible = { ...players, version: players.version + 1 }
  assert.throws(() => new Host(company, JSON.stringify(incompatible)), /Incompatible player checkpoint/)
  const stale = { ...players, cursor: 99999999 }
  assert.throws(() => new Host(company, JSON.stringify(stale)), /stale journal/)
  assert.throws(() => Host.restore('{}'), /Missing player state/)
  assert.throws(() => new Host(company, early), /Cannot replace active player state/)
  // Another wrapper must share the grant and retry window with its company.
  const wrapper = new Host(company)
  assert.deepEqual(wrapper.poll(owner.token, Date.now(), request).replies, result.replies)
  assert.equal(wrapper.poll(observer.token, Date.now(), {}).control.yours, false)
  company.step(30)
  group.sync()
  const next = await post('/poll', observer.token, { tick: 0, cursor: first.event_cursor })
  assert.equal(next.resync, false)
  const frame = JSON.parse(next.snapshot)
  assert.equal(frame.tick, 30)
  assert.equal(frame.sites[0].price, 0.50)
  await new Promise(resolve => server.close(resolve))
  assert.throws(() => new Host(company, early), /different network or tick/)
  const other = GameCompany.with_id('other', config)
  try {
    assert.throws(() => new Host(other, early), /different network or tick/)
  } finally {
    other.free()
  }
  const saved = group.checkpoint(host.playerState())
  const restored = ProtocolGroup.restore(saved)
  try {
    const current = new Host(restored.group.company, restored.privateState)
    const replay = current.poll(owner.token, Date.now(), request)
    assert.deepEqual(replay.replies, result.replies)
    assert.equal(JSON.parse(replay.snapshot).sites[0].price, 0.50)
    assert.equal(current.poll(observer.token, Date.now(), {}).control.yours, false)
    assert.throws(() => current.poll(owner.token, Date.now() + 121000, {}), /Join again/)
  } finally {
    restored.group.free()
  }
})

test('a stale journal refuses new input before resync and preserves original results', t => {
  const host = Host.demo(start)
  t.after(() => host.company.free())
  const tab = host.join(start)
  const submit = (id, view) => host.poll(tab, start, { ...view, batch: batch(1, id, { command: price }) })
  const good = submit(1, {})
  assert.equal(good.replies[0].outcome.status, 'applied')
  const sameTick = { tick: 0, cursor: 99999999 }
  assert.deepEqual(submit(1, sameTick).replies, good.replies)
  for (const [index, view] of [sameTick, { tick: 9, cursor: 0 }, { cursor: 0 }, { tick: 0 }].entries()) {
    const denial = submit(index + 2, view)
    assert.equal(denial.replies[0].outcome.reason, 'Station view expired')
    assert.equal(denial.resync, true)
    assert.equal(JSON.parse(denial.snapshot).sites[3].price, 0.5)
    assert.deepEqual(submit(index + 2, {}).replies, denial.replies)
  }
  assert.equal(JSON.parse(submit(6, {}).snapshot).sites[3].price, 0.55)
})

test('a transfer invalidates later commands in the same batch, also after restore', t => {
  let host = Host.demo(start)
  t.after(() => host.company.free())
  host.wake(start + 50)
  const a = host.join(start)
  const b = host.join(start)
  const pending = host.poll(b, start, { batch: batch(1, 1, { control: 'request' }) })
  assert.ok(pending.control.waiting)
  const requests = [
    { id: 1, intent: { control: 'handoff' } },
    { id: 2, intent: { command: price } },
  ]
  const submit = () => host.poll(a, start, { batch: { revision: pending.control.revision, requests } })
  const first = submit()
  assert.equal(first.control.yours, false)
  assert.equal(first.replies.length, 1)
  assert.equal(first.replies[0].request, 2)
  assert.equal(first.replies[0].outcome.reason, 'Network control changed')
  const checkpoint = host.checkpoint()
  const tamper = edit => {
    const data = JSON.parse(checkpoint)
    const sessions = JSON.parse(data.players)
    edit(sessions.grants)
    return JSON.stringify({ ...data, players: JSON.stringify(sessions) })
  }
  assert.throws(() => Host.restore(tamper(g => { g.owner = 'unknown' })), /Invalid player grant/)
  assert.throws(() => Host.restore(tamper(g => { g.pending = b })), /Invalid player grant/)
  assert.throws(() => Host.restore(tamper(g => { g.tabs[a].history[1].id = 1 })), /Invalid player retry/)
  host.company.free()
  host = Host.restore(checkpoint)
  const second = submit()
  assert.deepEqual(second.replies, first.replies)
  assert.equal(second.control.revision, first.control.revision)
  assert.equal(host.poll(b, start, {}).control.yours, true)
  assert.equal(JSON.parse(second.snapshot).sites[3].price, 0.45)
})
