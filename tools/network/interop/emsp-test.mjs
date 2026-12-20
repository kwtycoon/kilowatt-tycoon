// An independent 2.3.0 eMSP drives the installed CPO. No CSMS is attached,
// so each admission, command, constraint and bill has a single clear cause.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  authorizeOcpi, bindOcpiToken, CommandStatus, configureScenario, createCompany, Layout,
  operate, OperationKind, ProtocolGroup, ProtocolRoutes, readClock,
  TICK_HZ, TrafficProfile,
} from '@kwt/host/node'
import { Roaming } from './roaming.mjs'

const epoch = '2027-04-01T12:00:00Z'
const token = {
  country_code: 'DE', party_id: 'ABC', uid: 'CARD-1', type: 'RFID',
  contract_id: 'DE-ABC-000000001', issuer: 'Test', valid: true,
  whitelist: 'ALLOWED_OFFLINE', last_updated: epoch,
}

async function fixture(t) {
  const peer = new Roaming(process.argv[2])
  t.after(async () => {
    peer.group?.free()
    await peer.close()
  })
  await peer.start()
  const network = 'interop', code = 'E01'
  const routes = new ProtocolRoutes([{ network, code, csms: 'unused', emsp: 'kit', callbacks: peer.callbacks }])
  const sites = [Layout.Express, Layout.FirstStreet].map((layout, i) => ({
    site: i + 1, layout, supervised: true, random_faults: false, admission_timeout_ticks: 900,
    traffic_profile: TrafficProfile.Accelerated, arrivals_until: 0,
  }))
  const company = createCompany({ networkId: network, epoch, sites })
  configureScenario(company, { arrivals: [{
    tick: 60, location: 1, visit: 'booked', energy_kwh: 20, patience: 'high', inlet: 'Ccs1', vehicle: 'sedan',
  }] })
  company.step(1)
  const group = ProtocolGroup.attach(company, { ocpi: {
    network_code: code, base_url: peer.url, country_code: 'NL', party_id: 'TNM',
    emsp: { country_code: 'DE', party_id: 'ABC' },
  } })
  await peer.register(group, routes)
  const [location] = await peer.call('locations')
  const evse = location.evses[0]
  const target = { location_id: location.id, evse_uid: evse.uid }
  // A walk-in can choose a different cabinet than the one we reserved.
  let index = 0
  const port = () => {
    const { outlets } = JSON.parse(peer.group.company.advance(0)).sites[0]
    const occupied = outlets.findIndex(p => p.contact?.visit === 'booked')
    if (occupied >= 0) {
      index = occupied
      target.evse_uid = location.evses[index].uid
    }
    return outlets[index]
  }
  const restart = () => {
    const saved = peer.group.checkpoint()
    const { group } = ProtocolGroup.restore(saved)
    peer.group.free()
    peer.attach(group)
  }
  const until = async predicate => {
    for (let i = 0; i < 90; i++) {
      if (predicate(port())) return
      peer.group.company.step(TICK_HZ)
      await peer.flush()
    }
    assert.fail('No physical transition for ' + predicate)
  }
  const command = async (op, body, expected = 'ACCEPTED') => {
    const reply = await peer.call(op, undefined, { body })
    assert.equal(reply.result, expected, op)
  }
  const callbacks = async () => (await peer.call('stored')).results.map(r => [r.id, r.body.result])
  return { peer, evse, target, port, restart, until, command, callbacks }
}

test('reserve, extend and redeem one visit across two restarts, then reconcile the bill', async t => {
  const { peer, evse, target, port, restart, until, command, callbacks } = await fixture(t)
  for (const cap of ['RESERVABLE', 'CHARGING_PROFILE_CAPABLE', 'CHARGING_PREFERENCES_CAPABLE', 'REMOTE_START_STOP_CAPABLE',
    'RFID_READER', 'UNLOCK_CAPABLE']) assert.ok(evse.capabilities.includes(cap), cap)
  assert.equal((await peer.call('tariffs')).length, 2)
  assert.deepEqual(await peer.call('token', undefined, { token }), token)
  bindOcpiToken(peer.group.cpo, token, 'booked')
  const hold = { ...target, token, reservation_id: 'ride-1', authorization_reference: 'booking',
    expiry_date: '2027-04-01T12:04:00Z' }
  await command('hold', hold)
  assert.deepEqual(await callbacks(), [])
  const [handoff] = peer.group.take(peer.group.cpo)
  const heldAt = readClock(peer.group.company).tick
  peer.group.execute(peer.group.cpo, handoff.id, true)
  restart()
  await peer.flush()
  const [reserved] = await peer.call('sessions')
  assert.equal(reserved.status, 'RESERVATION')
  assert.equal(reserved.kwh, 0)
  assert.equal(reserved.connector_id, '#NA')
  assert.equal(reserved.authorization_reference, 'booking')
  assert.equal((await peer.call('locations'))[0].evses[0].status, 'RESERVED')
  assert.deepEqual((await peer.call('stored')).sessions, [reserved])
  peer.group.company.step(TICK_HZ)
  await peer.flush()
  await command('extend', { ...hold, expiry_date: '2027-04-01T12:08:00Z' })
  await peer.flush()
  assert.equal(port().reservation.until, 480 * TICK_HZ)
  await until(p => p.awaiting_admission)
  const connectedAt = port().contact.connected_tick
  authorizeOcpi(peer.group.cpo, port().contact.attempt, token)
  await peer.flush()
  await until(p => p.kw > 0)
  restart()
  const [active] = await peer.call('sessions')
  assert.equal(active.status, 'ACTIVE')
  assert.equal(active.id, reserved.id)
  assert.deepEqual(active.cdr_token, reserved.cdr_token)
  assert.deepEqual(peer.authorizations, [])
  const preferences = body => peer.call('preferences', active.id, { body })
  for (const profile_type of ['GREEN', 'CHEAP']) {
    assert.equal(await preferences({ profile_type }), 'PROFILE_TYPE_NOT_SUPPORTED')
  }
  assert.equal(await preferences({ profile_type: 'REGULAR' }), 'DEPARTURE_REQUIRED')
  const regular = { profile_type: 'REGULAR', departure_time: '2027-04-01T12:10:00Z' }
  assert.equal(await preferences(regular), 'ENERGY_NEED_REQUIRED')
  assert.equal(await preferences({ ...regular, energy_need: 200 }), 'NOT_POSSIBLE')
  assert.equal(await preferences({ ...regular, energy_need: 1 }), 'ACCEPTED')
  await peer.flush()
  peer.group.company.step(TICK_HZ)
  await peer.flush()
  const paced = port().kw
  assert.ok(paced > 3.5 && paced < 8, paced)
  assert.deepEqual((await peer.call('stored')).updates, [])
  for (const op of ['set', 'read', 'clear', 'stop']) {
    assert.equal((await peer.call(op, active.id)).result, 'ACCEPTED')
    await peer.flush()
    peer.group.company.step(TICK_HZ)
    await peer.flush()
    if (op === 'set' || op === 'read') assert.equal(port().kw, 3.5)
    if (op === 'clear') {
      assert.equal(port().kw, paced)
      assert.equal(await preferences({ profile_type: 'FAST' }), 'ACCEPTED')
      await peer.flush()
      await until(p => p.kw > paced)
    }
  }
  await until(p => !p.contact)
  const [final] = await peer.call('sessions')
  const [cdr] = await peer.call('cdrs')
  const stored = await peer.call('stored')
  assert.deepEqual(stored.cdrs, [cdr])
  assert.deepEqual(stored.sessions, [final])
  assert.equal(final.id, reserved.id)
  assert.equal(final.status, 'COMPLETED')
  assert.equal(cdr.session_id, final.id)
  assert.equal(cdr.start_date_time, reserved.start_date_time)
  assert.ok(Date.parse(active.start_date_time) > Date.parse(cdr.start_date_time))
  assert.equal(cdr.end_date_time, final.end_date_time)
  assert.ok(Math.abs(cdr.total_time * 3600000 - (Date.parse(cdr.end_date_time) - Date.parse(cdr.start_date_time))) < 1)
  const [reservation, ...charging] = cdr.charging_periods
  assert.equal(reservation.start_date_time, reserved.start_date_time)
  assert.equal(reservation.tariff_id, undefined)
  assert.ok(connectedAt > heldAt)
  assert.deepEqual(reservation.dimensions, [
    { type: 'RESERVATION_TIME', volume: (connectedAt - heldAt) / (TICK_HZ * 3600) },
  ])
  assert.deepEqual(charging, final.charging_periods.map(p => ({ ...p, dimensions: p.dimensions.filter(d => d.type === 'ENERGY') })))
  assert.equal(cdr.total_energy, final.kwh)
  assert.ok(Math.abs(cdr.total_energy * 1000 - port().wh) < 0.001)
  const rates = new Map(cdr.tariffs.map(t => [t.id, t.elements[0].price_components[0].price]))
  const dollars = charging.reduce((sum, p) => sum + rates.get(p.tariff_id) * p.dimensions[0].volume, 0)
  assert.ok(dollars > 0)
  assert.deepEqual(cdr.total_cost, { before_taxes: Math.round(dollars * 100) / 100 })
  assert.deepEqual(cdr.total_energy_cost, cdr.total_cost)
  assert.deepEqual(cdr.total_cost, final.total_cost)
  assert.deepEqual(cdr.cdr_token, reserved.cdr_token)
  assert.equal(cdr.authorization_reference, 'booking')
  assert.ok(stored.updates.every(r => r.id === active.id && r.body.charging_profile.duration === 3600))
  const watts = stored.updates.map(r => r.body.charging_profile.charging_profile_period[0].limit)
  assert.deepEqual(watts, [3500, Math.round(paced * 10000) / 10, evse.connectors[0].max_electric_power])
  assert.deepEqual(await callbacks(), ['hold', 'extend', 'set', 'read', 'clear', 'stop'].map(id => [id, 'ACCEPTED']))
  restart()
  assert.deepEqual(peer.routes.receive(peer.grant, peer.grant.endpoint, peer.stop.message), peer.stop.response)
  assert.deepEqual(peer.group.take(peer.group.cpo), [])
  await peer.flush()
  assert.equal((await callbacks()).length, 6)
  assert.equal((await peer.call('stop', active.id)).result, 'UNKNOWN_SESSION')
})

test('cancel a hold, repeat the cancellation, start by app and stop on the real connector', async t => {
  const { peer, target, port, until, command, callbacks } = await fixture(t)
  const app = { ...token, type: 'APP_USER', whitelist: 'NEVER' }
  bindOcpiToken(peer.group.cpo, app, 'booked')
  await command('hold', { ...target, token: app, reservation_id: 'ride-2', expiry_date: '2027-04-01T12:03:00Z' })
  await peer.flush()
  await command('cancel', { reservation_id: 'ride-2' })
  await peer.flush()
  await command('missing', { reservation_id: 'ride-2' })
  await peer.flush()
  assert.deepEqual(await callbacks(), [['hold', 'ACCEPTED'], ['cancel', 'ACCEPTED'], ['missing', 'UNKNOWN_RESERVATION']])
  const [cancelled] = await peer.call('sessions')
  assert.equal(cancelled.status, 'COMPLETED')
  assert.equal(cancelled.total_cost.before_taxes, 0)
  assert.deepEqual(await peer.call('cdrs'), [])
  await until(p => p.awaiting_admission)
  const start = { ...target, token: app, authorization_reference: 'phone' }
  await command('start', { ...start, connector_id: '99' }, 'REJECTED')
  await command('start', { ...start, connector_id: String(port().contact.attempt.connector.number) })
  await peer.flush()
  await until(p => p.kw > 0)
  const [, active] = await peer.call('sessions')
  assert.equal(active.status, 'ACTIVE')
  assert.equal(active.auth_method, 'COMMAND')
  assert.equal(active.authorization_reference, 'phone')
  assert.equal(active.cdr_token.type, 'APP_USER')
  assert.deepEqual(peer.authorizations, [])
  await command('stop', { session_id: active.id })
  await peer.flush()
  await until(p => !p.contact)
  assert.deepEqual((await callbacks()).slice(-2), [['start', 'ACCEPTED'], ['stop', 'ACCEPTED']])
  assert.equal((await peer.call('cdrs')).length, 1)
})

test('unlock the unpowered connector only after the car disconnects', async t => {
  const { peer, target, port, until, command, callbacks } = await fixture(t)
  await until(p => p.awaiting_admission)
  await command('unlock', { ...target, connector_id: String(port().contact.attempt.connector.number) })
  await peer.flush()
  await until(p => !p.contact)
  assert.deepEqual(await callbacks(), [['unlock', 'ACCEPTED']])
  assert.deepEqual(await peer.call('sessions'), [])
  assert.deepEqual(await peer.call('cdrs'), [])
})

for (const state of ['allowed', 'blocked', 'unknown']) {
  test('typed token PUT, PATCH, GET and online authorization for ' + state, async t => {
    const { peer, port, until, restart } = await fixture(t)
    const presented = { ...token, uid: 'DEABC000001', type: 'EMAID', whitelist: 'NEVER' }
    assert.deepEqual(await peer.call('token', undefined, { token: presented }), presented)
    const body = { valid: false, last_updated: '2027-04-01T12:00:01Z' }
    assert.deepEqual(await peer.call('patch', undefined, { token: presented, body }), { ...presented, ...body })
    if (state !== 'unknown') await peer.call('store', undefined, { token: {
      ...presented, valid: state === 'allowed', last_updated: '2027-04-01T12:00:02Z',
    } })
    restart()
    await until(p => p.awaiting_admission)
    const { country_code, party_id, uid, type } = presented
    authorizeOcpi(peer.group.cpo, port().contact.attempt, { country_code, party_id, uid, type })
    await peer.flush()
    assert.deepEqual(peer.authorizations, [{ path: 'tokens/DEABC000001/authorize?type=EMAID',
      status: state === 'unknown' ? 2004 : 1000 }])
    await peer.flush()
    if (state === 'allowed') {
      await until(p => p.kw > 0)
      const [session] = await peer.call('sessions')
      assert.equal(session.auth_method, 'AUTH_REQUEST')
      assert.equal(session.cdr_token.type, presented.type)
    } else {
      await until(p => !p.contact)
      assert.deepEqual(await peer.call('sessions'), [])
      assert.deepEqual(await peer.call('cdrs'), [])
    }
  })
}

test('pull two token pages and honor a newer revocation after restore', async t => {
  const { peer, port, until, restart } = await fixture(t)
  const owner = { country_code: token.country_code, party_id: token.party_id }
  const card = { ...token, whitelist: 'ALWAYS', language: 'de', visual_number: '8', group_id: 'fleet' }
  await peer.call('store', undefined, { token: card })
  await peer.call('store', undefined, { token: { ...card, uid: 'CARD-2' } })
  assert.equal(await peer.pullTokens(), 2)
  const body = { valid: false, last_updated: '2027-04-01T12:00:02Z' }
  assert.deepEqual(await peer.call('patch', undefined, { token: card, body }), { ...card, ...body })
  assert.equal(await peer.pullTokens(), 0)
  restart()
  await until(p => p.awaiting_admission)
  authorizeOcpi(peer.group.cpo, port().contact.attempt, { ...owner, uid: card.uid, type: card.type })
  await peer.flush()
  await until(p => !p.contact)
  assert.deepEqual(peer.authorizations, [])
  assert.deepEqual(await peer.call('sessions'), [])
})

test('a vehicle can present an uncached EMAID with no contract record', async t => {
  const { peer, port, until } = await fixture(t)
  const id = { country_code: 'DE', party_id: 'ABC', uid: 'DEABC123456789', type: 'EMAID' }
  await peer.call('store', undefined, { token: { ...token, ...id, whitelist: 'NEVER' } })
  await until(p => p.awaiting_admission)
  authorizeOcpi(peer.group.cpo, port().contact.attempt, id)
  await peer.flush()
  await peer.flush()
  await until(p => p.kw > 0)
  const [session] = await peer.call('sessions')
  assert.deepEqual(session.cdr_token, { ...id, contract_id: token.contract_id })
  assert.equal(session.auth_method, 'AUTH_REQUEST')
})

test('refresh endpoint discovery, rotate credentials, read individual resources and unregister', async t => {
  const { peer } = await fixture(t)
  const roles = await peer.call('credentials')
  assert.deepEqual(roles.map(r => [r.role, r.country_code, r.party_id]), [['CPO', 'NL', 'TNM']])
  assert.equal(await peer.call('rotate'), true)
  assert.deepEqual(await peer.call('credentials'), roles)
  const [location] = await peer.call('locations')
  const evse = location.evses[0], connector = evse.connectors[0]
  const records = await peer.call('inventory', undefined,
    { location: location.id, evse: evse.uid, connector: connector.id })
  assert.deepEqual(records, { location, evse, connector })
  const state = peer.group.checkpoint()
  for (const credential of [peer.inbound, peer.outbound]) assert.equal(state.includes(credential), false)
  assert.equal(await peer.call('unregister'), true)
  assert.throws(() => peer.routes.deliveries(peer.grant), /Expired grant/)
})

test('an operator cancellation notifies the eMSP on its latest reservation URL after restart', async t => {
  const { peer, target, port, command, restart, callbacks } = await fixture(t)
  bindOcpiToken(peer.group.cpo, token, 'booked')
  const booking = { ...target, token, reservation_id: 'ride-3' }
  await command('hold', { ...booking, expiry_date: '2027-04-01T12:03:00Z' })
  await peer.flush()
  await command('extend', { ...booking, expiry_date: '2027-04-01T12:05:00Z' })
  await peer.flush()
  restart()
  const { reservation, charger_id } = port()
  const decision = operate(peer.group.company, {
    kind: OperationKind.CancelReservation, charger: charger_id, id: reservation.id,
  })
  assert.equal(decision.status, CommandStatus.Applied)
  restart()
  await peer.flush()
  assert.deepEqual(await callbacks(), [
    ['hold', 'ACCEPTED'], ['extend', 'ACCEPTED'], ['extend', 'CANCELED_RESERVATION'],
  ])
  assert.equal((await peer.call('sessions'))[0].status, 'COMPLETED')
  assert.deepEqual(await peer.call('cdrs'), [])
})

test('an accepted start can still be declined by the host and retried by the driver', async t => {
  const { peer, target, port, until, command, restart, callbacks } = await fixture(t)
  await until(p => p.awaiting_admission)
  const request = { ...target, token: { ...token, type: 'APP_USER', whitelist: 'NEVER' } }
  await command('start', request)
  const { group } = peer
  const [pending] = group.take(group.cpo)
  assert.equal(group.execute(group.cpo, pending.id, false).status, CommandStatus.Rejected)
  restart()
  const { cpo } = peer.group
  assert.equal(peer.group.execute(cpo, pending.id, true).status, CommandStatus.Rejected)
  peer.group.complete(cpo, pending.id)
  await peer.flush()
  assert.deepEqual(await callbacks(), [['start', 'REJECTED']])
  assert.equal(port().wh, 0)
  assert.deepEqual(await peer.call('sessions'), [])
  await command('start', request)
  await peer.flush()
  await until(p => p.kw > 0)
  assert.deepEqual(await callbacks(), [['start', 'REJECTED'], ['start', 'ACCEPTED']])
})

for (const policy of ['ALLOWED_OFFLINE', 'NEVER']) {
  test('a lost real-time authorization respects ' + policy + ' after restore', async t => {
    const { peer, port, until, restart } = await fixture(t)
    const card = { ...token, whitelist: policy }
    await peer.call('token', undefined, { token: card })
    await until(p => p.awaiting_admission)
    authorizeOcpi(peer.group.cpo, port().contact.attempt, card)
    const [attempt] = peer.routes.deliveries(peer.grant)
    assert.equal(attempt.message.path, 'tokens/CARD-1/authorize?type=RFID')
    restart()
    const { cpo } = peer.group
    cpo.authorization_offline(BigInt(attempt.message.id))
    assert.throws(() => peer.routes.acknowledge(peer.grant, attempt, {
      status_code: 1000, data: { allowed: 'ALLOWED', token: card },
    }), /unknown delivery/)
    await peer.flush()
    if (policy === 'NEVER') {
      await until(p => !p.contact)
      assert.deepEqual(await peer.call('sessions'), [])
    } else {
      await until(p => p.kw > 0)
      assert.equal((await peer.call('sessions'))[0].auth_method, 'WHITELIST')
    }
  })
}

for (const visit of ['booked', 'absent']) {
  test('app start before plug-in for a driver who is ' + visit, async t => {
    const { peer, target, port, until, command, restart, callbacks } = await fixture(t)
    const app = { ...token, type: 'APP_USER', whitelist: 'NEVER' }
    const start = { location_id: target.location_id, token: app, authorization_reference: 'early-app' }
    await command('start', start, 'REJECTED')
    bindOcpiToken(peer.group.cpo, app, visit)
    await command('start', start)
    restart()
    await peer.flush()
    assert.deepEqual(await callbacks(), [])
    assert.deepEqual(await peer.call('sessions'), [])
    assert.ok(!port().reservation)
    if (visit === 'absent') {
      for (let i = 0; i < 59; i++) {
        peer.group.company.step(TICK_HZ)
        await peer.flush()
      }
      assert.deepEqual(await callbacks(), [])
      peer.group.company.step(TICK_HZ)
      await peer.flush()
      restart()
      await peer.flush()
      assert.deepEqual(await callbacks(), [['start', 'TIMEOUT']])
      assert.deepEqual(await peer.call('sessions'), [])
      assert.deepEqual(await peer.call('cdrs'), [])
    } else {
      await until(p => p.kw > 0)
      const [active] = await peer.call('sessions')
      assert.equal(active.authorization_reference, 'early-app')
      assert.equal(active.cdr_token.uid, app.uid)
      assert.equal(active.evse_uid, target.evse_uid)
      assert.equal(port().contact.visit, visit)
      assert.deepEqual(await callbacks(), [['start', 'ACCEPTED']])
    }
  })
}

test('an absolute profile in amps starts, changes and expires on a live sale across restart', async t => {
  const { peer, target, port, until, command, restart } = await fixture(t)
  await until(p => p.awaiting_admission)
  await command('start', { ...target, token })
  await peer.flush()
  await until(p => p.kw > 0)
  const [sale] = await peer.call('sessions')
  const [site] = await peer.call('locations')
  const outlet = site.evses.find(e => e.uid === sale.evse_uid)
  const head = outlet.connectors.find(c => c.id === sale.connector_id)
  const normal = port().kw
  const at = Date.parse(readClock(peer.group.company).utc)
  const schedule = {
    start_date_time: new Date(at + 2000).toISOString(), duration: 6, charging_rate_unit: 'A',
    charging_profile_period: [{ start_period: 0, limit: 10.5 }, { start_period: 3, limit: 20 }],
  }
  assert.equal((await peer.call('set', sale.id, { schedule })).result, 'ACCEPTED')
  await peer.flush()
  assert.equal((await peer.call('read', sale.id)).result, 'ACCEPTED')
  await peer.flush()
  const first = head.max_voltage * 10.5, second = head.max_voltage * 20
  const read = (await peer.call('stored')).results.find(r => r.id === 'read')
  assert.deepEqual(read.body.profile.charging_profile.charging_profile_period, [
    { start_period: 0, limit: head.max_electric_power }, { start_period: 2, limit: first },
    { start_period: 5, limit: second }, { start_period: 8, limit: head.max_electric_power },
  ])
  const advance = async seconds => {
    for (let i = 0; i < seconds; i++) {
      peer.group.company.step(TICK_HZ)
      await peer.flush()
    }
  }
  await advance(1)
  assert.equal(port().kw, normal)
  await advance(2)
  assert.ok(Math.abs(port().kw * 1000 - first) < 0.01)
  restart()
  await advance(3)
  assert.ok(Math.abs(port().kw * 1000 - second) < 0.01)
  await advance(3)
  assert.equal(port().kw, normal)
  const { updates } = await peer.call('stored')
  assert.deepEqual(updates.map(u => u.body.charging_profile.charging_profile_period[0].limit),
    [head.max_electric_power, first, second, head.max_electric_power])
  assert.equal((await peer.call('clear', sale.id)).result, 'ACCEPTED')
  await peer.flush()
  const afterClear = await peer.call('stored')
  assert.deepEqual(afterClear.results.at(-1), { id: 'clear', body: { result: 'UNKNOWN' } })
  assert.deepEqual(afterClear.updates, updates)
  assert.equal((await peer.call('sessions'))[0].id, sale.id)
  assert.equal((await peer.call('stop', sale.id)).result, 'ACCEPTED')
  await peer.flush()
  await until(p => !p.contact)
  const [bill] = await peer.call('cdrs')
  assert.equal(bill.session_id, sale.id)
  assert.ok(Math.abs(port().wh - bill.total_energy * 1000) < 0.001)
})

test('token URI escaping preserves reserved characters through the client, CPO and sender', async t => {
  const { peer, port, until } = await fixture(t)
  const card = { ...token, uid: 'card/2?x=1#%2F' }
  assert.deepEqual(await peer.call('token', undefined, { token: card }), card)
  await peer.call('store', undefined, { token: card })
  await until(p => p.awaiting_admission)
  authorizeOcpi(peer.group.cpo, port().contact.attempt, card)
  await peer.flush()
  await peer.flush()
  await until(p => p.kw > 0)
  assert.deepEqual(peer.authorizations, [{ path: 'tokens/card%2F2%3Fx%3D1%23%252F/authorize?type=RFID', status: 1000 }])
  assert.equal((await peer.call('sessions'))[0].cdr_token.uid, card.uid)
})
