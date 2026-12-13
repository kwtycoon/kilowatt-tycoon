import assert from 'node:assert/strict'
import { readFile, readdir } from 'node:fs/promises'
import { test } from 'node:test'
import Ajv from 'ajv'
import { beginOpening, importReport, opening, validateSnapshot } from '../../../assets/js/site/opening.js'
import { faultTypes } from '../../../assets/js/site/faults.js'
import { layouts } from '../../../assets/js/site/projection.js'
import { sites, observe } from '../demo/network.mjs'

const root = new URL('../contract/v1/', import.meta.url)
const load = async path => JSON.parse(await readFile(new URL(path, root), 'utf8'))
const schema = await load('snapshot.schema.json')
const ajv = new Ajv()
const valid = ajv.addSchema(schema, 'snapshot.schema.json').getSchema('snapshot.schema.json')
const message = ajv.compile(await load('messages.schema.json'))
const session = await load('fixtures/valid-session.json')
const faults = await load('fixtures/valid-faults.json')
const at = Date.parse(session.measurements.S1.measured_at)
const codes = seed => seed.warnings.map(w => w.code)
const rejected = (data, code, field) => assert.throws(() => validateSnapshot(data), { code, field })

test('published schemas, generated checks, catalog and fixtures agree', async () => {
  assert.deepEqual(schema.definitions.Layout.enum, layouts.map(l => l.id))
  assert.deepEqual(schema.definitions.FaultType.enum, faultTypes)
  for (const name of await readdir(new URL('fixtures/', root))) {
    if (!name.endsWith('.json')) continue
    const data = await load('fixtures/' + name)
    const ok = name.startsWith('valid-')
    assert.equal(valid(data), ok, name)
    if (ok) assert.ok(validateSnapshot(data, at).cabinets > 0)
    else assert.throws(() => validateSnapshot(data), name)
  }
  for (const site of sites) {
    const { snapshot } = observe(site, 0, at)
    assert.ok(valid(snapshot), ajv.errorsText(valid.errors))
    assert.equal(validateSnapshot(snapshot, at).cabinets, site.bays.length)
  }
})

test('case-insensitive IDs retain the limit, session, battery, outlet and measured zero', () => {
  const row = now => opening(session, now).rows[0]
  assert.deepEqual([row(at).capacity, row(at).limit_kw, row(at).capacity_kwh, row(at).soc], [350000, 120, 420, 41])
  assert.equal(row(at + 60_000).kw, 85)
  assert.equal(row(at + 60_001).kw, null)
  assert.equal(row(at - 1).kw, null)
  const input = structuredClone(session)
  input.measurements.S1.power_kw = 0
  assert.equal(opening(input, at).rows[0].kw, 0)
  input.sessions[0].start_date_time = new Date(at + 500).toISOString()
  assert.equal(opening(input, at + 1000).rows[0].kw, null)
  input.measurements.S1.power_kw = '85'
  rejected(input, 'INVALID_NUMBER', '/measurements/S1/power_kw')
  for (const field of ['limits_kw', 'vehicles', 'measurements']) {
    const [key, entry] = Object.entries(session[field])[0]
    const other = key.toLowerCase() === key ? key.toUpperCase() : key.toLowerCase()
    rejected({ ...session, [field]: { [key]: entry, [other]: entry } }, 'DUPLICATE_ID', '/' + field + '/' + other)
  }
})

test('averages and estimates retain provenance and never impersonate fresh outlet readings', () => {
  for (const source of ['averaged', 'estimated']) {
    const input = structuredClone(session)
    input.measurements.S1.source = source
    const seed = opening(input, at)
    assert.equal(seed.rows[0].kw, null)
    assert.deepEqual(seed.details[0].measurement, input.measurements.S1)
    assert.ok(codes(seed).includes('NON_INSTANTANEOUS_POWER'))
    assert.ok(codes(seed).includes('SIMULATED_POWER'))
  }
  const meters = { s1: { timestamp: session.measurements.S1.measured_at, sampledValue: [{
    measurand: 'Power.Active.Import', location: 'Outlet', value: 85, unitOfMeasure: { unit: 'W', multiplier: 3 },
  }] } }
  rejected({ ...session, meters }, 'CONFLICTING_POWER', '/measurements/S1')
  const input = { ...session, measurements: undefined, meters }
  assert.equal(opening(input, at + 60_000).rows[0].kw, 85)
  assert.equal(opening(input, at + 60_001).rows[0].kw, null)
  meters.s1.sampledValue[0].phase = 'L1'
  assert.equal(opening(input, at).rows[0].kw, null)
  delete meters.s1.sampledValue[0].phase
  meters.s1.sampledValue[0].value = '85'
  rejected(input, 'INVALID_NUMBER', '/meters/s1/sampledValue/0/value')
})

test('occupied visits are kept, disabled visits and conflicting states are disclosed', () => {
  const input = structuredClone(session)
  const evse = input.location.evses[0]
  for (const status of ['OCCUPIED', 'SUSPENDED', 'FINISHED']) {
    evse.status = status
    const seed = opening(input, at)
    assert.ok(seed.details[0].occupied)
    assert.equal(seed.rows[0].status, status)
    assert.ok(codes(seed).includes('STATUS_CONFLICT'))
  }
  evse.status = 'AVAILABLE'
  assert.equal(opening(input, at).rows[0].status, 'CHARGING')
  assert.equal(opening(input, at + 70_000).rows[0].status, 'OCCUPIED')
  for (const status of ['UNKNOWN', 'FAULTED', 'OUT_OF_ORDER', 'UNAVAILABLE', 'REMOVED']) {
    evse.status = status
    const seed = opening(input, at)
    assert.ok(codes(seed).includes('SESSION_UNRESOLVED'))
    assert.ok(!seed.details[0]?.occupied)
  }
  evse.status = 'CHARGING'
  input.sessions[0].evse_uid = '#NA'
  const missing = opening(input, at)
  assert.ok(codes(missing).includes('SESSION_UNRESOLVED'))
  assert.ok(codes(missing).includes('SYNTHETIC_VISIT'))
})

test('never accept an empty inventory entry, ambiguous session or unknown fault target', async () => {
  rejected(await load('fixtures/invalid-version.json'), 'UNSUPPORTED_VERSION', '/contract_version')
  rejected(await load('fixtures/invalid-connectors.json'), 'NO_CONNECTORS', '/location/evses/0/connectors')
  rejected(await load('fixtures/invalid-fault.json'), 'INVALID_FAULT', '/faults/AC-01/type')
  rejected({ ...session, sessions: [...session.sessions, ...session.sessions] }, 'AMBIGUOUS_SESSION', '/sessions/1/evse_uid')
  rejected({ ...session, faults: { bad: { type: 'cable_damage' } } }, 'UNKNOWN_EVSE', '/faults/bad')
  rejected({ ...session, faults: { 'dc-01': { type: 'cable_damage', connector_id: '4' } } },
    'UNKNOWN_CONNECTOR', '/faults/dc-01/connector_id')
  const input = structuredClone(faults)
  assert.equal(opening(input).rows[0].head, 1)
  assert.equal(opening(input).details[2].fault.connector_id, 'A')
  input.faults = {}
  assert.ok(codes(opening(input)).includes('SIMULATED_FAULT'))
})

test('a specialty map can fall back automatically, a pinned overflow is explicit', () => {
  const { snapshot } = observe(sites[0], 0, at)
  delete snapshot.layout
  snapshot.vehicles = Object.fromEntries(snapshot.sessions.map(s => [s.id, 'speedboat']))
  const seed = opening(snapshot, at)
  assert.equal(seed.layout, 'quick-charge')
  assert.ok(codes(seed).includes('LAYOUT_FALLBACK'))
  rejected({ ...snapshot, layout: 'marina' }, 'LAYOUT_CAPACITY', '/layout')
})

test('started needs complete Bevy placement and actual engagement, including cable faults', () => {
  const seed = opening(faults, at)
  const installed = seed.rows.map((row, i) => ({
    slot: row.slot, pad: [i, 2], vehicle: i === 2 ? 'sedan' : null, engaged: i === 2 ? 0 : null,
    leads: i === 0 ? ['CCS1', 'NACS'] : ['CCS1'], fault: row.fault, fault_head: [1, null, 0][i],
  }))
  const report = importReport(seed, installed)
  assert.deepEqual([report.cabinets, report.occupied_bays, report.restored_sessions, report.faulted_cabinets], [3, 1, 0, 3])
  assert.deepEqual(report.positions[0].fault, { type: 'cable_damage', source: 'supplied', connector_id: '2', game_lead: 'B' })
  assert.ok(message({ type: 'kwt:started', contract_version: 1, request_id: 'abc', ...report }), ajv.errorsText(message.errors))
  assert.throws(() => importReport(seed, installed.slice(1)), { code: 'PLACEMENT_FAILED', field: '/location/evses/0' })
  assert.throws(() => importReport({ ...seed, pads: [[11, 7]] }, installed), { code: 'PLACEMENT_FAILED', field: '/pads/0' })
  installed[2].vehicle = null
  assert.throws(() => importReport(seed, installed), { code: 'OCCUPANCY_FAILED' })
  installed[0].fault = null
  assert.throws(() => importReport(seed, installed), { code: 'FAULT_FAILED' })
})

test('hardware substitutions and the original lead rating are visible without sending driver data', () => {
  const input = structuredClone(session)
  input.sessions[0].cdr_token = { uid: 'PRIVATE' }
  input.location.evses[0].connectors.push({ id: '2', standard: 'CHADEMO', max_electric_power: 50000 })
  input.sessions[0].connector_id = '2'
  const seed = opening(input, at)
  assert.equal(seed.rows[0].lead_kw, 50)
  const report = importReport(seed, [{ slot: 1, pad: [1, 2], leads: ['CCS1', 'CCS1'], vehicle: 'sedan',
    engaged: 1, fault: null, fault_head: null }])
  assert.equal(report.positions[0].connector_id, '2')
  assert.equal(report.positions[0].connectors[1].max_electric_power, 50000)
  for (const code of ['CONNECTOR_APPROXIMATION', 'VEHICLE_SUBSTITUTED', 'SHARED_RATING', 'POWER_CAPPED']) {
    assert.ok(codes(report).includes(code))
  }
  assert.ok(!JSON.stringify([seed, report]).includes('PRIVATE'))
})

test('each frame accepts a single v1 handoff from its parent with a matching request', async t => {
  const host = 'https://portal.example'
  const previous = globalThis.window
  t.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
  const game = globalThis.window = new EventTarget()
  const events = []
  game.parent = { postMessage(data, origin) {
    assert.equal(origin, host)
    assert.ok(message(data), ajv.errorsText(message.errors))
    events.push(data)
  } }
  const start = () => beginOpening('#embed=' + encodeURIComponent(host))
  const send = (data, options) => game.dispatchEvent(Object.assign(new Event('message'), {
    origin: host, source: game.parent, data, ...options,
  }))
  const pending = start()
  const envelope = { ...events[0], type: 'kwt:open', site: session }
  send(envelope, { source: {} })
  send(envelope, { origin: 'https://wrong.example' })
  send({ ...envelope, request_id: 'stale' })
  send(envelope)
  const launch = await pending
  send({ ...envelope, site: null })
  launch.started([{ slot: 1, pad: [2, 16], leads: ['CCS1'], vehicle: 'bus', engaged: 0, fault: null, fault_head: null }])
  launch.fail(Error('secret'))
  assert.deepEqual(events.map(e => e.type), ['kwt:ready', 'kwt:accepted', 'kwt:started'])
  for (const [data, code] of [[{ contract_version: 2 }, 'UNSUPPORTED_VERSION'], [{ site: null }, 'SOURCE_UNAVAILABLE']]) {
    const other = start()
    send({ ...events.at(-1), type: 'kwt:open', site: session, ...data })
    await assert.rejects(other, { code })
    assert.equal(events.at(-1).code, code)
  }
})
