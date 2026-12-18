import assert from 'node:assert/strict'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import * as demo from '../demo/network.mjs'
import { pilotMeters, sites as pilotSites } from '../adapters/pilot.mjs'
import { placement, project } from '../../../assets/js/site/projection.js'
import { opening, readOpening } from '../../../assets/js/site/opening.js'
import { serve } from '../host/server.mjs'

const [depot, site, second] = demo.sites

function read(site) {
  const { snapshot } = demo.observe(site, 0)
  return { ...snapshot, meters: new Map(Object.entries(snapshot.meters)),
    vehicles: new Map(Object.entries(snapshot.vehicles)),
    limits_kw: new Map(Object.entries(snapshot.limits_kw ?? {})) }
}

test('the pilot accepts only the same station, physical attempt, OCPP transaction and lead', () => {
  const [express] = pilotSites
  const session = {
    status: 'ACTIVE', location_id: express.id, evse_uid: 'DC-01',
    connector_id: '2', id: 'DC-01-8',
  }
  const sample = {
    timestamp: '2026-12-17T18:00:03Z',
    sampledValue: [{ measurand: 'Power.Active.Import', value: 20000, unitOfMeasure: { unit: 'W' } }],
  }
  const wire = {
    eventType: 'Updated', evse: { id: 1, connectorId: 2 },
    transactionInfo: { transactionId: 'uuid' }, meterValue: [sample],
  }
  const event = {
    source: 'ocpp', direction: 'out', action: 'TransactionEvent',
    station: 'DC-01', attempt: 8, transaction: 'uuid', payload: [2, 'call', 'TransactionEvent', wire],
  }
  const snapshot = {
    protocol: 'ocpp2.0.1', peers: { 'DC-01': { transaction: 'uuid' } }, feed: [event],
  }
  const read = (patch = {}, overrides = {}) => pilotMeters(express, [{ ...session, ...patch }],
    { ...snapshot, ...overrides }).get(session.id)
  const meter = read()
  assert.equal(meter.sampledValue[0].location, 'Outlet')
  assert.equal(meter.sampledValue[0].value, 20000)
  assert.equal(meter.timestamp, sample.timestamp)
  assert.equal(read({ connector_id: '1' }), undefined)
  assert.equal(read({ location_id: 'first-street' }), undefined)
  assert.equal(read({}, { stale: true }), undefined)
  assert.equal(read({}, { feed: [{ ...event, station: 'DC-02' }] }), undefined)
  assert.equal(read({}, { feed: [{ ...event, attempt: 7 }] }), undefined)
  assert.equal(read({}, { peers: { 'DC-01': { transaction: 'other' } } }), undefined)
  wire.transactionInfo.transactionId = 'other'
  assert.equal(read(), undefined)
})

test('restrict owner, location, active session and connector before disclosing fields', () => {
  const data = read(site)
  const [session] = data.sessions
  session.cdr_token = { uid: 'secret' }
  session.authorization_reference = 'secret'
  data.sessions.push(
    { ...session, party_id: 'XYZ' }, { ...session, location_id: second.id },
    { ...session, status: 'COMPLETED' }, { ...session, evse_uid: '#NA' },
  )
  const rows = project(site, data)
  assert.equal(rows[0].session, session.id)
  assert.equal(JSON.stringify(rows).includes('secret'), false)
  assert.throws(() => project(second, data), /Unexpected location/)
  data.sessions.push({ ...session, id: 'conflict' })
  assert.throws(() => project(site, data), /Ambiguous session/)
  data.sessions.pop()
  session.connector_id = 'missing'
  assert.throws(() => project(site, data), /Unknown connector/)
  session.status = 'COMPLETED'
  const ended = project(site, data)[0]
  assert.equal(ended.status, 'CHARGING')
  for (const field of ['session', 'kw', 'soc', 'kwh']) assert.equal(ended[field], null)
})

test('distinguish zero, average, outlet power, rating and unknown readings', () => {
  const data = read(site)
  const [session] = data.sessions
  session.kwh = 0
  const [period] = session.charging_periods
  period.dimensions = [{ type: 'POWER', volume: 23 }, { type: 'STATE_OF_CHARGE', volume: 0 }]
  const meter = data.meters.get(session.id)
  const sample = meter.sampledValue[0]
  const now = Date.parse(meter.timestamp)
  const first = () => project(site, data, now)[0]
  sample.value = 185
  sample.unitOfMeasure = { unit: 'W', multiplier: 3 }
  assert.equal(first().capacity, 350000)
  assert.equal(first().kw, 185)
  assert.equal(first().soc, 0)
  assert.equal(first().kwh, 0)
  sample.value = 0
  assert.equal(first().kw, 0)
  assert.equal(project(site, data, now + 61000)[0].kw, null)
  sample.phase = 'L1'
  assert.equal(first().kw, null)
  delete sample.phase
  meter.sampledValue.push({ ...sample })
  assert.equal(first().kw, null)
  data.meters.clear()
  assert.equal(first().kw, null)
  period.dimensions[1].volume = 101
  assert.throws(first, /Invalid SOC/)
})

test('reordered inventory and removals preserve slot bindings and expose overflow', () => {
  const place = placement({ bays: ['A'] })
  const at = keys => place(keys.map(uid => ({ uid }))).map(r => [r.uid, r.slot])
  assert.deepEqual(at(['C', 'A', 'B']), [['A', 1], ['B', 2], ['C', 3]])
  assert.deepEqual(at(['C', 'D']), [['D', 2], ['C', 3]])
  assert.equal(at([...'ABCDEFGHI'])[8][1], 9)
  const data = read(site)
  data.location.evses[0].status = 'REMOVED'
  assert.equal(project(site, data).length, 7)
  data.location.evses.push({ uid: 'dc-01' })
  assert.throws(() => project(site, data), /Duplicate identifier/)
})

test('preserve the whole cabinet when a session chooses the second lead', () => {
  const data = read(site)
  const [evse] = data.location.evses
  evse.connectors[1].max_electric_power = 150000
  data.sessions[0].connector_id = '2'
  const [row] = project(site, data)
  assert.deepEqual(row.standards, ['SAE_J3400'])
  assert.deepEqual(row.leads, ['IEC_62196_T1_COMBO', 'SAE_J3400'])
  assert.equal(row.head, 1)
  assert.equal(row.capacity, 350000)
  assert.equal(row.dc, true)
})

test('serve only public display data, static assets and read-only routes', async t => {
  const dir = await mkdtemp(join(tmpdir(), 'kwt-viewer-'))
  t.after(() => rm(dir, { force: true, recursive: true }))
  const game = 'http://127.0.0.1:8795/'
  await writeFile(join(dir, 'index.html'), 'Locations')
  await writeFile(join(dir, 'private.json'), 'secret')
  let failure = 0, kwh = 1
  const source = {
    ...demo, sites: [{ ...site, token: 'secret' }, second],
    read(requested) {
      if (failure) throw new Response('private', { status: failure })
      const data = read(requested)
      data.sessions[0].kwh = kwh
      data.limits_kw.set("DC-01", 120)
      data.sessions[0].cdr_token = { uid: 'secret' }
      data.location.evses.reverse()
      return data
    },
  }
  for (const props of [{ hero: 'unknown' }, { layout: 'unknown' }, { pads: [[2, 3], [2, 3]] }]) {
    await assert.rejects(serve(dir, { ...source, sites: [{ ...site, ...props }] }, 0, game), /Invalid/)
  }
  const server = await serve(dir, source, 0, game)
  t.after(() => server.close())
  const url = 'http://127.0.0.1:' + server.address().port
  const request = (path, options) => fetch(url + path, options)
  assert.equal((await request('/observe?site=other')).status, 404)
  assert.equal((await request('/observe?site=harbour', { method: 'POST' })).status, 405)
  assert.equal((await request('/sites', { headers: { Origin: 'https://other.example' } })).status, 403)
  assert.equal((await request('/tools/viewer/demo.mjs')).status, 404)
  assert.equal((await request('/private.json')).status, 404)
  const directory = await (await request('/sites')).json()
  assert.equal(JSON.stringify(directory).includes('secret'), false)
  assert.equal(directory.sites[0].layout, 'first-street')
  assert.equal(await (await request('/')).text(), 'Locations')
  const observe = () => request('/observe?site=harbour')
  for (kwh of [1, 2]) {
    const result = await observe()
    assert.equal(result.headers.get('cache-control'), 'no-store')
    const snapshot = await result.json()
    assert.equal(JSON.stringify(snapshot).includes('secret'), false)
    const { rows } = opening(snapshot)
    assert.equal(rows[0].kwh, kwh)
    assert.equal(rows[0].uid, 'DC-01')
    assert.equal(rows[0].limit_kw, 120)
  }
  for (failure of [503, 401, 403, 404]) {
    const result = await observe()
    assert.equal(result.status, failure === 503 ? 502 : failure)
    assert.equal(await result.text(), '')
  }
})

test('a depot snapshot separates the rating, station limit and outlet sample', () => {
  const data = demo.observe(depot, 0).snapshot
  const seed = opening(data)
  assert.equal(seed.rows.length, 20)
  assert.equal(seed.rows.filter(r => r.status === 'CHARGING').length, 19)
  const [busy, idle] = seed.rows
  assert.deepEqual([busy.capacity, busy.limit_kw, busy.kw], [350000, 120, 85])
  assert.deepEqual([busy.vehicle_type, busy.capacity_kwh, busy.target_soc], ['bus', 420, 88])
  assert.equal(idle.status, 'AVAILABLE')
  assert.deepEqual([idle.limit_kw, idle.kw], [75, null])
  data.limits_kw = { 'DC-01': 0 }
  delete data.meters
  const [stopped, clear] = opening(data).rows
  assert.deepEqual([stopped.limit_kw, stopped.kw, clear.limit_kw], [0, null, null])
  for (const limit of [-1, '120', Infinity, 1e50]) {
    data.limits_kw = { 'DC-01': limit }
    assert.throws(() => opening(data))
  }
})

test('traffic can start quiet or be disabled without dropping seeded sessions', () => {
  const data = demo.observe(depot, 0).snapshot
  assert.equal(opening(data).traffic, 'low')
  assert.equal(opening(data.location).traffic, 'low')
  const now = Date.now()
  const expected = opening(data, now).rows
  for (const traffic of ['off', 'low', 'medium', 'high']) {
    const seed = opening({ ...data, traffic }, now)
    assert.equal(seed.traffic, traffic)
    assert.deepEqual(seed.rows, expected)
  }
  for (const traffic of ['all', 0, false, 'Low', null]) {
    assert.throws(() => opening({ ...data, traffic }), /traffic/)
  }
})

test('only active vehicle hints select a template and opening battery', () => {
  const data = demo.observe(site, 0).snapshot
  delete data.layout
  const key = data.sessions[0].id
  data.vehicles[key] = 'snowmobile'
  assert.equal(opening(data).layout, 'first-street', 'one snowmobile does not relocate a mixed fleet')
  assert.equal(opening({ ...data, vehicles: { [key]: 'snowmobile' } }).layout, 'frostpeak')
  data.vehicles[key] = { type: 'semi', target_soc: 80 }
  assert.equal(opening(data).layout, 'fleet-depot')
  data.sessions[0].status = 'COMPLETED'
  assert.equal(opening(data).layout, 'first-street')
  assert.equal(opening(data).rows.find(r => r.uid === data.sessions[0].evse_uid).vehicle_type, null)
  data.sessions[0].status = 'ACTIVE'
  data.vehicles[key].target_soc = 101
  assert.throws(() => opening(data))
  data.vehicles[key] = { type: 'suv', capacity_kwh: 0 }
  assert.throws(() => opening(data))
})

test('a click and refresh take independent readings with the same session start', async () => {
  const now = Date.now()
  const a = demo.observe(site, 0, now).snapshot
  const b = demo.observe(site, 60, now + 60000).snapshot
  assert.equal(a.sessions[0].start_date_time, b.sessions[0].start_date_time)
  assert.ok(Math.abs(b.sessions[0].kwh - a.sessions[0].kwh - 185 / 60) < 1e-8)
  assert.equal(opening(a, now).rows[0].kw, 185)
  assert.equal(opening(a, now + 60001).rows[0].kw, null)
  a.sessions[0].cdr_token = { uid: 'secret' }
  const initial = await readOpening('#' + new URLSearchParams({site: JSON.stringify(a)}))
  assert.equal(JSON.stringify(initial).includes('secret'), false)
  assert.deepEqual(initial.rows.map(r => r.uid), site.bays)
  assert.deepEqual(opening(a.location).rows.map(r => r.slot), [1, 2, 3, 4, 5, 6, 7, 8])
  await assert.rejects(readOpening('#site=' + 'x'.repeat(128 * 1024)))
})

test('all mock locations have matching inventory and vehicles', () => {
  const layouts = new Set()
  for (const s of demo.sites) {
    assert.equal(s.equipment.length, s.fleet.length)
    const data = demo.observe(s, 0).snapshot
    const seed = opening(data)
    layouts.add(seed.layout)
    assert.ok(seed.rows.some(r => r.status === 'CHARGING' && r.vehicle_type && r.kw > 0))
    assert.ok(seed.rows.every(r => r.kw * 1000 <= r.capacity))
  }
  assert.equal(layouts.size, 8)
})

test('the loopback adapter never promotes pre-session power and preserves a fault conflict', async t => {
  const dir = await mkdtemp(join(tmpdir(), 'kwt-snapshot-'))
  t.after(() => rm(dir, { force: true, recursive: true }))
  const data = read(site)
  const [first] = data.sessions
  const at = Date.now()
  first.start_date_time = new Date(at - 5000).toISOString()
  data.meters.get(first.id).timestamp = new Date(at - 6000).toISOString()
  const server = await serve(dir, { sites: [site], read: () => data }, 0, 'http://127.0.0.1:8795')
  t.after(() => server.close())
  const get = async () => opening(await (await fetch('http://127.0.0.1:' +
    server.address().port + '/observe?site=' + site.id)).json())
  const reading = await get()
  assert.equal(reading.rows[0].kw, null)
  data.faults = new Map([['dc-01', { type: 'cable_damage', connector_id: '2' }]])
  const faulted = await get()
  assert.equal(faulted.rows[0].fault, 'cable_damage')
  assert.equal(faulted.rows[0].head, 1)
  assert.ok(faulted.warnings.some(w => w.code === 'SESSION_UNRESOLVED'))
  assert.ok(faulted.warnings.some(w => w.code === 'STATUS_CONFLICT'))
})
