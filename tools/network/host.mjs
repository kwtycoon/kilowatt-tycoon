// Local acceptance exercise. Only this Node test supplies mock peer replies.
// Production hosts own transport, scheduling, authorization and storage.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const dir = process.argv[2] ?? fileURLToPath(new URL('.', import.meta.url))
const js = pathToFileURL(resolve(dir, 'kwt_host.js'))
const binary = readFileSync(new URL('./kwt_host_bg.wasm', js))
const module = new WebAssembly.Module(binary)
const { initSync, GameCompany, OcppStation, OcpiCpo } = await import(js)
initSync({ module })
const epoch = '2026-01-01T00:00:00Z'
const configs = [{ site: 1, layout: 'Express', start: 43200, seed: 42, supervised: true, random_faults: false, arrivals_until: 1 }]

for (const version of ['ocpp1.6', 'ocpp2.0.1']) {
  const modern = version === 'ocpp2.0.1'
  let company = GameCompany.with_id('trial', JSON.stringify(configs))
  company.step(1)
  const charger = JSON.parse(company.equipment())[0].id
  let station = new OcppStation(company, JSON.stringify(charger), version, epoch)
  let cpo = new OcpiCpo(company, '{}', epoch)
  const request = (path, options = {}) => JSON.parse(cpo.handle_request(JSON.stringify({ method: 'GET', path, ...options }))).body
  const delivered = []
  function acknowledge() {
    for (const msg of JSON.parse(cpo.take_outbound())) {
      delivered.push(msg)
      cpo.receive_response(BigInt(msg.id), '{"status_code":1000}')
    }
  }
  station.connected()
  let cursor = BigInt(JSON.parse(company.advance(0)).event_cursor)
  let starts = 0
  let samples = 0
  let ends = 0
  let restored = false
  function sync() {
    station.sync(company)
    for (let n = 0; n < 64; n++) {
      const commands = JSON.parse(station.take_commands())
      const messages = station.take_outbound()
      if (!commands.length && !messages.length) {
        cpo.sync(company)
        acknowledge()
        return
      }
      for (const { id, command } of commands) {
        assert.equal(command.network_id, 'trial')
        assert.ok(['authorize', 'constraint', 'stop'].includes(command.operation.kind))
        const result = company.operate(JSON.stringify(command))
        assert.notEqual(JSON.parse(result).status, 'rejected')
        station.command_result(BigInt(id), result)
      }
      for (const raw of messages) {
        const [kind, id, action, body] = JSON.parse(raw)
        if (kind === 3) { assert.equal(action.status, 'Accepted'); continue }
        assert.equal(kind, 2, raw)
        let reply = {}
        if (action === 'BootNotification') reply = { status: 'Accepted', interval: 30, currentTime: epoch }
        if (action === 'Heartbeat') reply = { currentTime: epoch }
        if (action === 'Authorize') reply = { [modern ? 'idTokenInfo' : 'idTagInfo']: { status: 'Accepted' } }
        if (action === 'StartTransaction') reply = { transactionId: 73, idTagInfo: { status: 'Accepted' } }
        if (action === 'StartTransaction' || body.eventType === 'Started') starts++
        if (action === 'StopTransaction' || body.eventType === 'Ended') {
          assert.equal(modern ? body.transactionInfo.stoppedReason : body.reason, 'Remote')
          if (modern) assert.equal(body.triggerReason, 'RemoteStop')
          ends++
        }
        if (action === 'MeterValues' || body.triggerReason === 'MeterValuePeriodic') samples++
        station.receive(JSON.stringify([3, id, reply]))
      }
      station.sync(company)
    }
    throw Error('adapter did not settle')
  }
  sync()
  const schedule = { chargingRateUnit: 'W', chargingSchedulePeriod: [{ startPeriod: 0, limit: 40000 }] }
  const common = { stackLevel: 1, chargingProfilePurpose: 'TxDefaultProfile', chargingProfileKind: 'Relative' }
  const body = modern
    ? { evseId: 1, chargingProfile: { ...common, id: 1, chargingSchedule: [{ ...schedule, id: 1 }] } }
    : { connectorId: 0, csChargingProfiles: { ...common, chargingProfileId: 1, chargingSchedule: schedule } }
  station.receive(JSON.stringify([2, 'profile', 'SetChargingProfile', body]))
  sync()
  function restore() {
    const saved = { company: company.checkpoint(), station: station.checkpoint(company), cpo: cpo.checkpoint(company) }
    station.free()
    cpo.free()
    company.free()
    company = GameCompany.restore(saved.company)
    station = OcppStation.restore(company, saved.station)
    cpo = OcpiCpo.restore(company, saved.cpo)
  }
  let meter
  for (let second = 0; second < 90; second++) {
    for (let i = 0; i < 30; i++) { company.step(1); sync() }
    const snapshot = JSON.parse(company.snapshot_since(cursor))
    cursor = BigInt(snapshot.event_cursor)
    meter = snapshot.sites[0].outlets[0]
    if (meter.wh <= 0) continue
    assert.ok(meter.kw > 0 && meter.kw <= 40.001)
    if (restored && samples > 1) break
    if (!restored) {
      restore()
      assert.equal(JSON.parse(company.advance(0)).sites[0].outlets[0].wh, meter.wh)
      restored = true
    }
  }
  assert.ok(restored && samples > 1 && starts === 1)
  const [session] = request('sessions').data
  assert.equal(session.kwh, JSON.parse(cpo.meter(session.id)).energy_wh / 1000)
  assert.equal(JSON.parse(cpo.meter(session.id)).power_kw, meter.kw)
  const stop = { method: 'POST', request_id: 'halt', body: {
    session_id: session.id, response_url: 'https://example.invalid/outcome'
  } }
  assert.equal(request('commands/STOP_SESSION', stop).data.result, 'ACCEPTED')
  const [pending] = JSON.parse(cpo.take_commands())
  assert.equal(pending.command.operation.kind, 'stop')
  // The host stores its own copy of the handed-off operation. Restore
  // before executing it and ensure it does not get handed off twice.
  restore()
  assert.equal(cpo.take_commands(), '[]')
  assert.deepEqual(JSON.parse(cpo.pending_commands()), [pending.id])
  const result = company.operate(JSON.stringify(pending.command))
  assert.equal(JSON.parse(result).status, 'pending')
  cpo.command_result(BigInt(pending.id), result)
  sync()
  restore()
  for (let i = 0; i < 600 && ends === 0; i++) { company.step(1); sync() }
  assert.equal(ends, 1)
  const [cdr] = request('cdrs').data
  assert.equal(cdr.session_id, session.id)
  assert.equal(cdr.total_energy, request('sessions/' + session.id).data.kwh)
  assert.equal(delivered.filter(m => m.path === stop.body.response_url && m.body.result === 'ACCEPTED').length, 1)
  restore()
  request('commands/STOP_SESSION', stop)
  sync()
  assert.equal(cpo.take_commands(), '[]')
  assert.equal(delivered.filter(m => m.path === 'cdrs').length, 1)
  console.log(version, { charger, kW: meter.kw, Wh: meter.wh, starts, samples, ends, restored, cdr: cdr.id })
  cpo.free()
  station.free()
  company.free()
}


// Upgrades preserve installed hardware. A physical sale and replacement
// retire the old endpoint and its leads even on the same tile.
{
  let company = GameCompany.with_id('inventory', JSON.stringify([{ ...configs[0], arrivals_until: 0 }]))
  company.step(1)
  const before = JSON.parse(company.equipment())
  const [removed, retained] = before
  let cpo = new OcpiCpo(company, '{}', epoch)
  let old = new OcppStation(company, JSON.stringify(removed.id), 'ocpp1.6', epoch)
  const play = (action, installation = 0) =>
    company.apply(JSON.stringify({ network_id: 'inventory', site: 1, installation, action }))
  play({ kind: 'upgrade', id: 'DynamicPricing' })
  assert.deepEqual(JSON.parse(company.equipment()), before)
  const build = { kind: 'build', tile: removed.pad, kit: { finish: 0, swivel: false } }
  play({ ...build, tool: 'Sell' })
  play({ ...build, tool: 'ChargerDCFC50' }, 1)
  const [same, replacement] = JSON.parse(company.equipment())
  assert.deepEqual(same, retained)
  assert.notEqual(replacement.id.serial, removed.id.serial)
  assert.deepEqual(replacement.pad, removed.pad)
  assert.notEqual(JSON.stringify(replacement.connectors[0][0]), JSON.stringify(removed.connectors[0][0]))
  old.sync(company)
  cpo.sync(company)
  assert.ok(old.is_retired())
  const saved = [company.checkpoint(), old.checkpoint(company), cpo.checkpoint(company)]
  old.free()
  cpo.free()
  company.free()
  company = GameCompany.restore(saved[0])
  old = OcppStation.restore(company, saved[1])
  cpo = OcpiCpo.restore(company, saved[2])
  assert.ok(old.is_retired())
  assert.deepEqual(JSON.parse(company.equipment()), [retained, replacement])
  const [location] = JSON.parse(cpo.handle_request('{"method":"GET","path":"locations"}')).body.data
  assert.equal(location.evses.length, 3)
  assert.equal(new Set(location.evses.map(e => e.uid)).size, 3)
  assert.equal(location.evses.filter(e => e.status === 'REMOVED').length, 1)
  const updated = new OcppStation(company, JSON.stringify(replacement.id), 'ocpp2.0.1', epoch)
  updated.connected()
  assert.equal(JSON.parse(updated.take_outbound()[0])[2], 'BootNotification')
  const stale = { type: 'operate', network_id: 'inventory',
    operation: { kind: 'limit', charger: removed.id, kw: 11 } }
  assert.equal(JSON.parse(company.operate(JSON.stringify(stale))).status, 'rejected')
  console.log('Upgrade, replacement and restored connector identities passed')
  updated.free()
  old.free()
  cpo.free()
  company.free()
}
