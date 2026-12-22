// This runs in a clean offline installation. Use the pinned build validator
// here only. Applications import the JSON Schema or use Rust's actual parser.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { test } from 'node:test'
import * as contract from '@kwt/host/contract'
import {
  ActionKind, CommandStatus, ControlRequest, createCompany, createCpo, createStation, createVen, executeGame, handleOcpi,
  CampaignLocation, Host, HostSaveState, Layout, LOCATION_INFO, OcpiMethod, OcpiModule, OcpiVersion, OcppAction, OcppVersion,
  OcpiCommand, ocpiCommand, OcpiStatus, OcppMessageType, receiveOcpp, sendOcpp, takeOcpp,
  importOcpiTokens, bindOcpiToken, authorizeOcpi, ocpiChargingPreferences, ocpiChargingProfile,
  ocpiToken, readOcpiPage, OcpiTokenType, OcpiWhitelistType, OcpiProfileType, OcpiChargingRateUnit,
  OfflineReason, operate, OperationKind, ProtocolGroup, readClock, readEquipment, readReport,
  release_manifest, setBreaker, StrategyControl, TICK_HZ, TrafficProfile,
} from '@kwt/host/node'

const schema = JSON.parse(readFileSync(new URL(import.meta.resolve('@kwt/host/schema.json'))))
const Ajv = createRequire(process.env.KWT_BUILD_TOOLS)('ajv')
const validator = new Ajv({ strict: false, validateFormats: false })
validator.addSchema(schema, 'contract')
function check(name, value, expected = true) {
  const validate = validator.getSchema(name === 'PollRequest' ? 'contract' : 'contract#/definitions/' + name)
  assert.equal(validate(value), expected, name + ': ' + validator.errorsText(validate.errors))
}

const now = Date.parse('2028-01-01T00:00:00Z')
test('storage status names are available to the embedding host', () => {
  assert.deepEqual(HostSaveState, { Failed: 'failed', Retrying: 'retrying', Stored: 'stored' })
})
const site = { site: 1, layout: Layout.Express, traffic_profile: TrafficProfile.Accelerated }
const options = { networkId: 'depot', nowMs: now, sites: [site] }
const command = {
  network_id: 'depot', site: 1, installation: 0,
  action: { kind: ActionKind.Strategy, control: StrategyControl.EnergyPrice, decrease: false },
}
const submit = (revision, id, intent) => ({ batch: { revision, requests: [{ id, intent }] } })

test('the adapter contract describes replayable physical events', () => {
  const company = createCompany(options)
  try {
    const charger = readEquipment(company)[0].id
    setBreaker(company, charger, true)
    const batch = JSON.parse(company.events_since(0n))
    check('EventBatch', batch)
    const opened = batch.events.find(entry => entry.event.breaker_changed)
    assert.deepEqual(opened.event.breaker_changed, { charger, open: true })
    check('Transition', { breaker_changed: { charger, opened: true } }, false)
  } finally {
    company.free()
  }
})

test('contract constants are frozen and agree with the installed guest and schema', () => {
  const manifest = JSON.parse(release_manifest())
  assert.equal(contract.Layout, Layout)
  assert.equal(contract.INTERFACE_VERSION, manifest.interface)
  assert.equal(TICK_HZ, manifest.tick_hz)
  assert.equal(contract.OCPP_MAX_STACK_LEVEL, 200)
  assert.equal(contract.OCPP_MAX_PROFILES, 64)
  assert.equal(contract.RESTART_TICKS, 180 * TICK_HZ)
  assert.equal(contract.MAX_REQUESTS, schema.definitions.Batch.properties.requests.maxItems)
  assert.deepEqual(Object.values(Layout).sort(), Object.keys(manifest.layout_revisions).sort())
  assert.deepEqual(Object.values(OcppVersion), manifest.protocols.ocpp)
  assert.equal(contract.OpenAdrVersion.V310, manifest.protocols.openadr)
  assert.equal(contract.OpenAdrQuery.ProgramId, 'programID')
  assert.equal(contract.OcppMeasurand.PowerActiveImport, 'Power.Active.Import')
  assert.equal(OcpiVersion.V230, manifest.protocols.ocpi)
  assert.deepEqual(Object.values(OcpiModule), schema['x-kwt'].ocpi.endpoints.map(([module]) => module))
  assert.deepEqual(Object.values(OcppAction), [...new Set(schema['x-kwt'].ocpp.flatMap(v => v.actions))].sort())
  for (const [name, values] of Object.entries(contract)) {
    if (typeof values !== 'object') continue
    assert.ok(Object.isFrozen(values), name)
    if (schema.definitions[name]) for (const value of Object.values(values)) check(name, value)
  }
  assert.throws(() => { Layout.Express = 'invalid' }, TypeError)
  assert.equal(OcppVersion.V201, 'ocpp2.0.1')
  assert.equal(OcpiMethod.Get, 'GET')
  assert.equal(CommandStatus.Pending, 'pending')
})

test('a VEN exposes the shared OpenADR configuration, query and delivery contract', t => {
  const config = { program_id: 'p', ven_name: 'company', resources: { 1: 'depot' } }
  check('OpenAdrConfig', config)
  check('OpenAdrConfig', { ...config, resources: { unknown: 'depot' } }, false)
  const company = createCompany(options)
  const ven = createVen(company, config)
  t.after(() => { ven.free(); company.free() })
  const [registration] = JSON.parse(ven.take_outbound())
  check('OpenAdrOutbound', registration)
  assert.equal(registration.path, contract.OpenAdrPath.Vens)
  const query = new URLSearchParams(JSON.parse(ven.events_query(0)))
  assert.equal(query.get(contract.OpenAdrQuery.Limit), String(contract.OPEN_ADR_PAGE_SIZE))
})

test('rack offers require the installation, work, quoted ceiling and revision', () => {
  const company = createCompany(options)
  try {
    const offer = { work: contract.RackWork.Reset, revision: 0, max_cents: 0 }
    const action = { kind: ActionKind.ServiceRack, outlet: 0, offer }
    const request = { ...command, charger_id: readEquipment(company)[0].id, action }
    check('GameCommand', request)
    const visit = { incident: 1, revision: 3, estimated_cents: 1969 }
    const retry = { ...request, action: { kind: ActionKind.Retry, outlet: 0, visit } }
    check('GameCommand', retry)
    check('GameCommand', { ...retry, action: { ...retry.action, visit: { incident: 1 } } }, false)
    assert.equal(executeGame(company, retry).status, CommandStatus.Rejected)
    check('GameCommand', { ...request, action: { ...action, offer: { ...offer, work: 'replace_everything' } } }, false)
    check('GameCommand', { ...request, action: { ...action, offer: { work: offer.work } } }, false)
    // A valid shape cannot authorize work on a healthy cabinet.
    assert.equal(executeGame(company, request).status, CommandStatus.Rejected)
  } finally {
    company.free()
  }
})

test('campaign locations advertise only layouts the host can start', () => {
  assert.equal(contract.CampaignLocation, CampaignLocation)
  assert.equal(contract.LOCATION_INFO, LOCATION_INFO)
  assert.equal(Object.keys(CampaignLocation).length, 8)
  assert.deepEqual(LOCATION_INFO[CampaignLocation.QuickChargeExpress], {
    name: 'QuickCharge Express', layouts: [Layout.Express, Layout.Edison],
  })
  assert.deepEqual(LOCATION_INFO[CampaignLocation.FirstStreetStation].layouts, [Layout.FirstStreet, Layout.EightBay])
  assert.deepEqual(LOCATION_INFO[CampaignLocation.CanalStreet].layouts, [])
  const sites = []
  const names = new Map()
  for (const id of Object.values(CampaignLocation)) {
    const info = LOCATION_INFO[id]
    assert.ok(Object.isFrozen(info) && Object.isFrozen(info.layouts))
    assert.equal(typeof info.name, 'string')
    for (const layout of info.layouts) {
      const site = 23 + 7 * sites.length
      sites.push({ site, layout })
      names.set(site, info.name)
    }
    check('SiteConfig', { site: 23, layout: id }, false)
    assert.throws(() => createCompany({ ...options, sites: [{ site: 23, layout: id }] }))
  }
  assert.deepEqual(sites.map(s => s.layout).sort(), Object.values(Layout).sort())
  const company = createCompany({ ...options, sites })
  let cpo
  try {
    const equipment = readEquipment(company)
    const ids = new Set(equipment.map(charger => charger.id.location))
    assert.deepEqual(ids, new Set(names.keys()))
    // Two layouts at one property share its name but have separate live IDs.
    cpo = createCpo(company, { network_code: 'DEP' })
    const { body } = handleOcpi(cpo, { method: OcpiMethod.Get, path: OcpiModule.Locations })
    assert.equal(body.status_code, OcpiStatus.Success)
    assert.equal(body.data.length, sites.length)
    for (const [site, name] of names) {
      const live = body.data.find(location => location.id === 'DEP-LOC-site-' + site)
      assert.equal(live?.name, name)
      assert.equal(live.evses.length, equipment.filter(charger => charger.id.location === site).length)
    }
  } finally {
    cpo?.free()
    company.free()
  }
})

test('structured company, game, operator, and player messages agree with their schemas', t => {
  check('SiteConfig', site)
  check('SiteConfig', { ...site, traffic_profile: { custom: { dc_kwh: [10, 20] } } })
  const host = Host.live(options)
  const { company } = host
  t.after(() => company.free())
  const charger = readEquipment(company)[0]
  check('InstalledCharger', charger)
  check('NetworkClock', readClock(company))
  check('BusinessReport', readReport(company))
  check('GameCommand', command)
  const result = executeGame(company, command)
  check('CommandOutcome', result)
  assert.equal(result.status, CommandStatus.Applied)
  const operation = { kind: OperationKind.Limit, charger: charger.id, kw: 17.25 }
  check('Operation', operation)
  const decision = operate(company, operation)
  check('CommandOutcome', decision)
  assert.equal(decision.status, CommandStatus.Applied)
  const a = host.join(now)
  const b = host.join(now)
  const opening = host.poll(a, now, {})
  check('PollResponse', opening)
  const ask = submit(opening.control.revision, 1, { control: ControlRequest.Request })
  check('PollRequest', ask)
  const waiting = host.poll(b, now, ask)
  assert.equal(waiting.control.waiting, true)
  const pass = submit(waiting.control.revision, 1, { control: ControlRequest.Handoff })
  assert.equal(host.poll(a, now, pass).control.yours, false)
  const next = host.poll(b, now, {})
  const request = submit(next.control.revision, 2, { command })
  check('PollRequest', request)
  const response = host.poll(b, now, request)
  check('PollResponse', response)
  assert.equal(response.replies[0].outcome.status, CommandStatus.Applied)
  host.wake(now + 1000)
  assert.equal(readClock(company).tick, TICK_HZ)
})

test('a connected breaker controls the same installation as the OCPP adapter', t => {
  const host = Host.live(options)
  const { company } = host
  const [{ id: charger }, { id: other }] = readEquipment(company)
  const station = createStation(company, charger, OcppVersion.V201)
  t.after(() => { station.free(); company.free() })
  station.connected()
  const [[, id]] = takeOcpp(station)
  receiveOcpp(station, [OcppMessageType.CallResult, id, {
    status: 'Accepted', currentTime: readClock(company).utc, interval: 30,
  }])
  const a = host.join(now)
  const b = host.join(now)
  const opening = host.poll(a, now, {})
  const revision = opening.control.revision
  const breaker = (open, charger_id = charger) => ({ command: {
    ...command, charger_id, action: { kind: ActionKind.Operate, input: {
      kind: contract.PlayerInputKind.Breaker, outlet: 0, open,
    } },
  } })
  const send = (tab, id, intent) => {
    const poll = submit(revision, id, intent)
    check('PollRequest', poll)
    return host.poll(tab, now, poll).replies[0].outcome
  }
  assert.equal(send(b, 1, breaker(true)).status, CommandStatus.Rejected)
  assert.equal(send(a, 1, breaker(true, other)).status, CommandStatus.Rejected)
  const supplied = () => {
    station.sync(company)
    assert.equal(station.reachable(), station.powered())
    return station.powered()
  }
  assert.equal(supplied(), true)
  const first = send(a, 2, breaker(true))
  assert.equal(first.status, CommandStatus.Applied)
  assert.equal(supplied(), false)
  assert.deepEqual(takeOcpp(station), [])
  const main = open => ({ kind: OperationKind.MainBreaker, location: 1, open })
  assert.equal(operate(company, main(true)).status, CommandStatus.Applied)
  assert.equal(send(a, 3, breaker(false)).status, CommandStatus.Applied)
  assert.deepEqual(send(a, 2, breaker(true)), first)
  assert.equal(supplied(), false)
  assert.equal(operate(company, main(false)).status, CommandStatus.Applied)
  assert.equal(supplied(), true)
  const [[, , boot, payload]] = takeOcpp(station)
  assert.equal(boot, OcppAction.BootNotification)
  assert.equal(payload.reason, 'PowerUp')
})

// One charger on a deterministic site, a CSMS that accepts everything, and a
// host that opens and closes the socket only from reachable().
function powerRig(t, version) {
  const company = createCompany({ networkId: 'depot', epoch: '2027-12-31T12:00:00Z', sites: [{
    site: 1, layout: Layout.FirstStreet, start: 43200, supervised: true, random_faults: false,
    traffic_profile: TrafficProfile.Accelerated, arrivals_until: 1,
  }] })
  company.step(1)
  const group = ProtocolGroup.attach(company, { ocpp: version })
  t.after(() => group.free())
  const [station] = group.stations
  const rig = { company, station, charger: readEquipment(company)[0].id, sent: [], closed: [], open: true }
  rig.site = () => JSON.parse(company.advance(0)).sites[0]
  rig.port = () => rig.site().outlets[0]
  const answer = action => {
    const accepted = { status: 'Accepted' }
    const currentTime = readClock(company).utc
    if (action === OcppAction.BootNotification) return { ...accepted, interval: 30, currentTime }
    if (action === OcppAction.Heartbeat) return { currentTime }
    if (action === OcppAction.Authorize) return version === OcppVersion.V16 ? { idTagInfo: accepted } : { idTokenInfo: accepted }
    if (action === OcppAction.StartTransaction) return { transactionId: 73, idTagInfo: accepted }
    return {}
  }
  const service = () => {
    for (let n = 0; n < 256; n++) {
      group.sync()
      const commands = group.take(station)
      for (const { id } of commands) {
        assert.notEqual(group.execute(station, id, true).status, CommandStatus.Rejected)
        group.complete(station, id)
      }
      const frames = takeOcpp(station)
      if (!frames.length && !commands.length) return
      for (const [, id, action, body] of frames) {
        rig.sent.push({ action, body })
        receiveOcpp(station, [OcppMessageType.CallResult, id, answer(action)])
      }
    }
    assert.fail('station did not settle')
  }
  // The host's part. Never disconnect for a power cut and never drop the queue.
  rig.tick = () => {
    service()
    if (rig.open && !station.reachable()) {
      rig.closed.push(station.offline_reason())
      station.disconnected()
      rig.open = false
    } else if (!rig.open && station.reachable()) {
      assert.equal(station.offline_reason(), undefined)
      station.connected()
      rig.open = true
    }
    service()
  }
  rig.until = (predicate, label) => {
    for (let i = 0; i < 3600 && !predicate(); i++) {
      company.step(1)
      rig.tick()
    }
    assert.ok(predicate(), label)
  }
  rig.count = action => rig.sent.filter(m => m.action === action).length
  rig.ended = ({ action, body }) => action === OcppAction.StopTransaction || body.eventType === 'Ended'
  rig.build = (tool, tile) => executeGame(company, {
    network_id: 'depot', site: 1, installation: rig.site().installation,
    action: { kind: ActionKind.Build, tool, tile, kit: { finish: 0, swivel: false } },
  })
  station.connected()
  rig.tick()
  return rig
}

for (const version of Object.values(OcppVersion)) {
  test(version + ' a breaker reboots the charger and a lost link only reconnects it', t => {
    const power = powerRig(t, version)
    power.until(() => power.port().wh > 10, 'the car charges')
    const wh = power.port().wh
    const at = power.sent.length
    assert.equal(setBreaker(power.company, power.charger, true).status, CommandStatus.Applied)
    power.tick()
    // Silent at once, and the host knows why.
    assert.deepEqual(power.closed, [OfflineReason.PowerOff])
    assert.equal(power.station.powered(), false)
    for (let i = 0; i < 5 * TICK_HZ; i++) {
      power.company.step(1)
      power.tick()
    }
    assert.equal(power.sent.length, at)
    assert.equal(power.port().wh, wh)
    assert.equal(setBreaker(power.company, power.charger, false).status, CommandStatus.Applied)
    power.tick()
    assert.ok(power.open)
    const [boot] = power.sent.slice(at)
    assert.equal(boot.action, OcppAction.BootNotification)
    if (version === OcppVersion.V201) assert.equal(boot.body.reason, 'PowerUp')
    assert.equal(power.count(OcppAction.BootNotification), 2)
    const stops = power.sent.filter(power.ended)
    assert.equal(stops.length, 1)
    const [{ body: stop }] = stops
    if (version === OcppVersion.V16) {
      assert.deepEqual([stop.reason, stop.meterStop], ['PowerLoss', Math.round(wh)])
    } else {
      assert.equal(stop.transactionInfo.stoppedReason, 'PowerLoss')
      assert.equal(stop.meterValue[0].sampledValue[0].value, Math.round(wh * 1000) / 1000)
    }

    const link = powerRig(t, version)
    link.until(() => link.port().wh > 10, 'the car charges')
    // Busy buildings around the lot drown out the charger's signal.
    link.build(contract.BuildTool.AmenityWifiRestrooms, [0, 3])
    link.build(contract.BuildTool.AmenityWifiRestrooms, [0, 6])
    link.build(contract.BuildTool.AmenityRestaurant, [5, 0])
    link.until(() => !link.open, 'the link drops')
    assert.deepEqual(link.closed, [OfflineReason.LinkLost])
    assert.ok(link.station.powered() && link.port().offline)
    const before = link.sent.length
    // Stay disconnected for a full sampling interval so a reading precedes the stop.
    const offlineWh = link.port().wh
    link.company.step(TICK_HZ)
    link.tick()
    assert.equal(link.open, false)
    assert.ok(link.port().wh > offlineWh)
    const { session } = link.port().contact
    assert.notEqual(operate(link.company, { kind: OperationKind.Stop, session }).status, CommandStatus.Rejected)
    link.until(() => link.port().receipts === 1, 'the car leaves')
    assert.equal(link.sent.length, before)
    link.build(contract.BuildTool.Sell, [0, 6])
    link.until(() => link.open, 'the link returns')
    // No new boot. The readings and the stop stored meanwhile go out in order.
    assert.equal(link.count(OcppAction.BootNotification), 1)
    const late = link.sent.slice(before)
    const end = late.findIndex(link.ended)
    assert.ok(end > 0)
    const reading = version === OcppVersion.V16 ? OcppAction.MeterValues : OcppAction.TransactionEvent
    assert.ok(late.slice(0, end).every(m => m.action === reading))
    assert.equal(link.sent.filter(link.ended).length, 1)
    assert.equal(link.station.offline_reason(), undefined)
  })
}

test('a site publishes its forecast and preserves each writer’s grid limit', t => {
  const company = createCompany({ ...options, nowMs: now + (16 * 3600 - 1) * 1000 })
  t.after(() => company.free())
  const utility = { kind: OperationKind.Import, location: 1, kw: 45 }
  const operator = { kind: OperationKind.OperatorImport, location: 1, kw: 50, until: 60 }
  for (const operation of [utility, operator]) {
    check('Operation', operation)
    assert.equal(operate(company, operation).status, CommandStatus.Applied)
  }
  const before = JSON.parse(company.advance(TICK_HZ - 1)).sites[0]
  assert.equal(before.weather.current_weather, 'Sunny')
  assert.deepEqual(before.import_limits, { utility: { kw: 45, until: null }, operator: { kw: 50, until: 60 } })
  assert.equal(before.import_limit_kw, 45)
  assert.equal(operate(company, { ...operator, kw: -1 }).status, CommandStatus.Rejected)
  const after = JSON.parse(company.advance(1)).sites[0]
  assert.equal(after.weather.current_weather, 'Overcast')
  assert.equal(after.weather.current_weather, before.weather.forecast[0])
  assert.equal(after.weather.forecast[0], before.weather.forecast[1])
  assert.deepEqual(after.import_limits, before.import_limits)
})

test('bad options, misspellings and lossy numbers never become decisions', t => {
  for (const bad of [{ layout: 'express' }, { traffic_profile: 'acelerated' }, { siet: 1 }]) {
    check('SiteConfig', { ...site, ...bad }, false)
    assert.throws(() => createCompany({ ...options, sites: [{ ...site, ...bad }] }))
  }
  assert.throws(() => createCompany({ ...options, nowMs: 0.1 }), RangeError)
  assert.throws(() => createCompany({ ...options, epoch: '2028-01-01T00:00:00Z' }), TypeError)
  assert.throws(() => createCompany({ ...options, nowMS: 20 }), TypeError)
  const host = Host.live(options)
  const { company } = host
  t.after(() => company.free())
  const charger = readEquipment(company)[0].id
  const token = host.join(now)
  for (const kw of [NaN, Infinity, -Infinity, Number.MAX_SAFE_INTEGER + 1]) {
    assert.throws(() => operate(company, { kind: OperationKind.Limit, charger, kw }), RangeError)
  }
  for (const malformed of [
    submit(1, 1, { control: 'reqest' }), submit(1, 0, { command }),
    submit(1, 1, { command: { ...command, action: { kind: ActionKind.Strategy } } }),
    submit(1, 1, { command: { ...command, action: {
      kind: ActionKind.SetStrategy, control: StrategyControl.EnergyPrice, step: -1,
    } } }),
    submit(1, 1, { command: { type: 'operate', network_id: 'depot', operation: { kind: 'reset', charger } } }),
    { batch: { revision: 1, requests: Array.from({ length: contract.MAX_REQUESTS + 1 },
      (_, i) => ({ id: i + 1, intent: { command } })) } },
  ]) {
    check('PollRequest', malformed, false)
    assert.throws(() => host.poll(token, now, malformed))
  }
  assert.throws(() => createStation(company, charger, 'ocpp2'))
  assert.throws(() => ProtocolGroup.attach(company, { ocpp: 'ocpp20' }))
  assert.throws(() => ProtocolGroup.attach(company, { ocpp: OcppVersion.V16, ocpi: { network_cod: 'DEP' } }))
  assert.equal(company.network_id(), 'depot', 'failed attachment leaves the caller in control')
  assert.equal(readClock(company).tick, 0)
})

test('manual groups reject a duplicate cabinet or a foreign network before taking ownership', t => {
  const local = createCompany(options)
  const other = createCompany({ ...options, networkId: 'other' })
  const [{ id }] = readEquipment(local)
  const station = createStation(local, id, OcppVersion.V201)
  const duplicate = createStation(local, id, OcppVersion.V16)
  const cpo = createCpo(local)
  const foreign = createCpo(other)
  t.after(() => {
    for (const resource of [station, duplicate, cpo, foreign, local, other]) resource.free()
  })
  assert.throws(() => new ProtocolGroup(local, [station, duplicate], cpo), /Duplicate/)
  assert.throws(() => new ProtocolGroup(local, [station], foreign), /another network/)
  assert.throws(() => new ProtocolGroup(other, [station], foreign), /another network/)
  assert.throws(() => new ProtocolGroup(local, [], station), TypeError)
  assert.equal(readClock(local).tick, 0)
})

for (const ocpp of Object.values(OcppVersion)) {
  test('attach ' + ocpp + ' to all cabinets and route OCPI with named values', t => {
    const host = Host.live(options)
    const group = ProtocolGroup.attach(host.company, { ocpp, ocpi: { network_code: 'DEP' } })
    t.after(() => group.free())
    assert.equal(group.stations.length, readEquipment(host.company).length)
    assert.ok(group.stations.length > 0)
    assert.ok(Object.isFrozen(group.stations) && Object.isFrozen(group.endpoints))
    for (const station of group.stations) {
      assert.equal(JSON.parse(station.identity()).protocol, ocpp)
      station.connected()
      const [[kind, boot, name]] = takeOcpp(station)
      assert.equal(kind, OcppMessageType.Call)
      assert.equal(name, OcppAction.BootNotification)
      receiveOcpp(station, [OcppMessageType.CallResult, boot,
        { status: 'Accepted', currentTime: readClock(host.company).utc, interval: 30 }])
      assert.throws(() => sendOcpp(station, OcppAction.BootNotification, {}))
      assert.throws(() => sendOcpp(station, OcppAction.Reset, {}))
      const id = sendOcpp(station, OcppAction.DataTransfer, { vendorId: 'KWT' })
      assert.ok(id)
    }
    const request = { method: OcpiMethod.Get, path: OcpiModule.Locations }
    check('OcpiRequest', request)
    const response = handleOcpi(group.cpo, request)
    check('OcpiResponse', response)
    assert.equal(response.body.status_code, OcpiStatus.Success)
    assert.equal(OcpiStatus.Success, 1000)
    const stop = ocpiCommand(OcpiCommand.StopSession, 'stop-1',
      { session_id: 'absent', response_url: 'https://example.invalid/stopped' })
    assert.equal(stop.path, 'commands/STOP_SESSION')
    check('OcpiRequest', stop)
    assert.equal(handleOcpi(group.cpo, stop).body.data.result, contract.OcpiCommandResponse.UnknownSession)
    assert.throws(() => ocpiCommand('stop_session', 'id', {}))
    assert.equal(response.body.data.length, 1)
  })
}

test('typed OCPI reads, named token policy and charging controls use one physical sale', () => {
  const company = createCompany({ ...options, sites: [
    { ...site, supervised: true, arrivals_until: 1, random_faults: false },
    { ...site, site: 2, arrivals_until: 0, random_faults: false },
  ] })
  assert.throws(() => ProtocolGroup.attach(company, { ocpi: {}, admission: 'ocpp' }))
  const group = ProtocolGroup.attach(company, { ocpi: {} })
  const { cpo } = group
  assert.equal(group.stations.length, 0)
  const port = () => JSON.parse(company.advance(0)).sites[0].outlets[0]
  const accept = request => {
    check('OcpiRequest', request)
    const { body } = handleOcpi(cpo, request)
    assert.equal(body.status_code, OcpiStatus.Success, body.status_message)
    return body.data
  }
  const service = () => {
    group.sync()
    for (const { id } of group.take(cpo)) {
      assert.notEqual(group.execute(cpo, id, true).status, CommandStatus.Rejected)
      group.complete(cpo, id)
    }
    group.sync()
    const batch = JSON.parse(cpo.take_outbound())
    for (const { id, path } of batch) {
      assert.ok(!path.startsWith('tokens/'))
      cpo.receive_response(BigInt(id), '{"status_code":1000}')
    }
    return batch
  }
  const until = predicate => {
    for (let i = 0; i < 90 && !predicate(port()); i++) {
      company.step(TICK_HZ)
      service()
    }
    assert.ok(predicate(port()), predicate.toString())
  }
  try {
    company.step(1)
    service()
    const page = readOcpiPage(cpo, OcpiModule.Locations, { limit: 1 })
    assert.deepEqual([page.limit, page.total, page.nextOffset], [1, 2, 1])
    check('OcpiLocation', page.items[0])
    const next = readOcpiPage(cpo, OcpiModule.Locations, { limit: 1, offset: page.nextOffset })
    assert.equal(next.nextOffset, null)
    assert.notEqual(next.items[0].id, page.items[0].id)
    assert.throws(() => readOcpiPage(cpo, OcpiModule.Commands))
    assert.throws(() => readOcpiPage(cpo, OcpiModule.Locations, { limit: 0 }))
    check('OcpiTariff', readOcpiPage(cpo, OcpiModule.Tariffs).items[0])
    const owner = { country_code: 'DE', party_id: 'ABC' }
    const tag = { ...owner, uid: 'A /B?C#%', type: OcpiTokenType.Rfid }
    const card = { ...tag, contract_id: 'DE-ABC-000000001', issuer: 'Test', valid: true,
      whitelist: OcpiWhitelistType.Always, last_updated: '2028-01-01T00:00:00Z' }
    check('OcpiTokenIdentity', tag)
    check('OcpiToken', card)
    assert.throws(() => importOcpiTokens(cpo, owner, [card, { ...card, country_code: 'FR' }]))
    const get = ocpiToken(OcpiMethod.Get, tag)
    assert.equal(get.path, 'tokens/DE/ABC/A%20%2FB%3FC%23%25')
    assert.equal(handleOcpi(cpo, get).body.status_code, OcpiStatus.UnknownToken)
    assert.equal(importOcpiTokens(cpo, owner, [card]), 1)
    assert.equal(importOcpiTokens(cpo, owner, [card]), 0)
    const patch = { language: 'nl', last_updated: '2028-01-01T00:00:01Z' }
    accept(ocpiToken(OcpiMethod.Patch, tag, patch))
    assert.deepEqual(accept(get), { ...card, ...patch })
    assert.throws(() => ocpiToken(OcpiMethod.Patch, tag, { valid: false }))
    assert.throws(() => ocpiToken(OcpiMethod.Get, { ...tag, uid: '..' }))
    const latest = { ...card, last_updated: '2028-01-01T00:00:02Z' }
    accept(ocpiToken(OcpiMethod.Put, latest))
    assert.deepEqual(accept(get), latest)
    until(p => p.awaiting_admission)
    const { attempt, visit } = port().contact
    bindOcpiToken(cpo, tag, 'someone-else')
    assert.throws(() => authorizeOcpi(cpo, attempt, tag))
    bindOcpiToken(cpo, tag, visit)
    authorizeOcpi(cpo, attempt, tag)
    service()
    until(p => p.kw > 0)
    bindOcpiToken(cpo, tag, null)
    const [active] = readOcpiPage(cpo, OcpiModule.Sessions).items
    check('OcpiSession', active)
    assert.equal(active.auth_method, contract.OcpiAuthMethod.Whitelist)
    assert.equal(active.cdr_token.uid, tag.uid)
    const callback = { response_url: 'https://peer.invalid/result' }
    const preference = { profile_type: OcpiProfileType.Fast }
    assert.equal(accept(ocpiChargingPreferences('pref', active.id, preference)),
      contract.OcpiChargingPreferencesResponse.Accepted)
    const charging_profile = { charging_rate_unit: OcpiChargingRateUnit.W,
      charging_profile_period: [{ start_period: 0, limit: 5000 }] }
    check('OcpiChargingProfile', charging_profile)
    const set = ocpiChargingProfile(OcpiMethod.Put, 'set', active.id, { ...callback, charging_profile })
    assert.equal(accept(set).result, 'ACCEPTED')
    const messages = service()
    const update = messages.find(m => m.path === 'chargingprofiles/' + active.id)
    check('OcpiActiveChargingProfile', update.body)
    assert.equal(update.body.charging_profile.charging_profile_period[0].limit, 5000)
    until(p => p.kw === 5)
    assert.equal(accept(ocpiChargingProfile(OcpiMethod.Get, 'read', active.id, { ...callback, duration: 10 })).result,
      'ACCEPTED')
    assert.equal(service().find(m => m.path === callback.response_url).body.profile.charging_profile.duration, 10)
    assert.equal(accept(ocpiChargingProfile(OcpiMethod.Delete, 'clear', active.id, callback)).result, 'ACCEPTED')
    service()
    until(p => p.kw > 5)
    assert.equal(accept(ocpiCommand(OcpiCommand.StopSession, 'stop', { ...callback, session_id: active.id })).result,
      'ACCEPTED')
    service()
    until(p => !p.contact)
    const [cdr] = readOcpiPage(cpo, OcpiModule.Cdrs).items
    check('OcpiCdr', cdr)
    assert.equal(cdr.session_id, active.id)
    assert.equal(cdr.total_energy, readOcpiPage(cpo, OcpiModule.Sessions).items[0].kwh)
  } finally {
    group.free()
  }
})
