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
const configs = [{ site: 1, layout: 'Express', start: 43200, seed: 42, supervised: true, traffic_profile: 'accelerated', random_faults: false, arrivals_until: 1 }]

// A late wake, a backward correction, daylight saving and an offline
// restart all use the original UTC anchor. No system timers in the guest.
{
  const origin = Date.parse('2027-03-14T06:59:59Z')
  const sites = JSON.stringify([
    { site: 1, layout: 'Express', utc_offset_seconds: -18000, random_faults: false },
    { site: 2, layout: 'FirstStreet', utc_offset_seconds: 19800, random_faults: false },
    { site: 3, layout: 'Edison', utc_offset_seconds: -21600, arrivals_until: 0 },
  ])
  assert.throws(() => GameCompany.live('live', origin + 0.5, sites))
  assert.throws(() => GameCompany.with_epoch('live', 'invalid', sites))
  let company = GameCompany.live('live', origin + 510, sites)
  assert.equal(company.ticks_due(origin + 510), 15n)
  assert.equal(company.ticks_due(origin + 33), 0n)
  assert.equal(company.ticks_due(origin + 34), 1n)
  const clock = () => JSON.parse(company.clock())
  assert.equal(clock().next_tick_ms, origin + 34)
  for (const delay of [510, 480, 515, 999, 1000, 3211]) {
    const now = origin + delay
    while (company.ticks_due(now)) company.step(1)
    assert.equal(company.ticks_due(now), 0n)
    assert.equal(Date.parse(clock().utc), origin + Math.floor(clock().tick * 1000 / 30))
    if (delay === 999) assert.throws(() => company.set_utc_offset(1, -14400))
    if (delay !== 1000) continue
    const before = clock()
    company.set_utc_offset(1, -14400)
    company.set_utc_offset(1, -14400)
    // A different site's local clock repeats midnight on the same tick.
    company.set_utc_offset(3, -25200)
    const saved = company.checkpoint()
    company.free()
    company = GameCompany.restore(saved)
    assert.deepEqual(clock(), before)
    const frame = JSON.parse(company.snapshot_since(0n))
    assert.deepEqual(frame.clock, before)
    assert.deepEqual(frame.sites.map(s => s.local_seconds), [10800, 45000, 0])
    assert.deepEqual(frame.sites.map(s => s.utc_offset_seconds), [-14400, 19800, -25200])
    assert.equal(company.ticks_due(origin + 3211), 66n)
  }
  assert.equal(clock().tick, 96)
  assert.equal(JSON.parse(company.advance(0)).sites[2].period, 0)
  company.free()
  console.log('Live UTC pacing, offset transition and recovery passed')
}

// A custom physical session, one local afternoon spanning UTC midnight.
{
  const sites = [{
    site: 1, layout: 'FirstStreet', utc_offset_seconds: -18000, arrivals_until: 1,
    traffic_profile: { custom: { arrivals_per_day: 86400, hourly_weights: Array(24).fill(1),
      ac_kwh: [10, 10], ac_minutes: [60, 60] } },
  }]
  let company = GameCompany.with_epoch('ac', '2027-12-31T23:59:30Z', JSON.stringify(sites))
  for (let i = 0; i < 30; i++) company.step(30)
  const midnight = JSON.parse(company.advance(0))
  assert.equal(midnight.company.day, 2)
  assert.equal(midnight.company.game.ledger.current_date, '2028-01-01')
  assert.equal(midnight.sites[0].local_seconds, 19 * 3600)
  assert.ok(midnight.delivered_wh > 0)
  const saved = company.checkpoint()
  company.free()
  company = GameCompany.restore(saved)
  for (let i = 0; i < 30; i++) company.step(30)
  const later = JSON.parse(company.advance(0))
  assert.equal(later.sites[0].arrivals, 1)
  assert.equal(later.sites[0].visits['visit-00000'].max_charge_kw, 10)
  assert.ok(Math.abs(later.delivered_wh - midnight.delivered_wh - 10_000 / 120) < 0.01)
  assert.ok(Math.abs(later.delivered_wh - later.company.game.total_energy_delivered_kwh * 1000) < 0.001)
  company.free()
  console.log('Custom AC demand and UTC rollover during delivery passed')
}

for (const version of ['ocpp1.6', 'ocpp2.0.1']) {
  transaction(version, 'remote-stop')
  transaction(version, 'full-charge')
}

function transaction(version, mode) {
  const modern = version === 'ocpp2.0.1'
  const full = mode === 'full-charge'
  const epoch = full ? '2027-12-31T23:45:00Z' : '2027-12-31T12:00:00Z'
  const origin = Date.parse(epoch)
  // Seed 3 selects the first Express cabinet. A single 120 kW vehicle
  // requests 20 kWh, so the 40 kW profile should take half an hour.
  let company = full
    ? GameCompany.live('trial', origin, JSON.stringify([{
        site: 1, layout: 'Express', seed: 3, supervised: true, utc_offset_seconds: -18000,
        arrivals_until: 1, traffic_profile: { custom: {
          arrivals_per_day: 86400, hourly_weights: Array(24).fill(1),
          dc_kwh: [20, 20], dc_minutes: [10, 10]
        } }
      }]))
    : GameCompany.with_epoch('trial', epoch, JSON.stringify(configs))
  company.step(1)
  const charger = JSON.parse(company.equipment())[0].id
  const wrong = new Date(origin - 86400000).toISOString()
  assert.throws(() => new OcppStation(company, JSON.stringify(charger), version, wrong))
  assert.throws(() => new OcpiCpo(company, '{}', wrong))
  let station = new OcppStation(company, JSON.stringify(charger), version)
  let cpo = new OcpiCpo(company, '{}')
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
        assert.ok(['authorize', 'constraint', 'session_constraint', 'stop'].includes(command.operation.kind))
        const result = company.operate(JSON.stringify(command))
        assert.notEqual(JSON.parse(result).status, 'rejected')
        station.command_result(BigInt(id), result)
      }
      for (const raw of messages) {
        const [kind, id, action, body] = JSON.parse(raw)
        if (kind === 3) { assert.equal(action.status, 'Accepted'); continue }
        assert.equal(kind, 2, raw)
        let reply = {}
        const { utc } = JSON.parse(company.clock())
        if (body.timestamp) assert.equal(Date.parse(body.timestamp), Date.parse(utc), action)
        for (const reading of body.meterValue ?? []) {
          assert.equal(Date.parse(reading.timestamp), Date.parse(utc), action)
        }
        if (action === 'BootNotification') reply = { status: 'Accepted', interval: 30, currentTime: utc }
        if (action === 'Heartbeat') reply = { currentTime: utc }
        if (action === 'Authorize') reply = { [modern ? 'idTokenInfo' : 'idTagInfo']: { status: 'Accepted' } }
        if (action === 'StartTransaction') reply = { transactionId: 73, idTagInfo: { status: 'Accepted' } }
        if (action === 'StartTransaction' || body.eventType === 'Started') starts++
        if (action === 'StopTransaction' || body.eventType === 'Ended') {
          const reason = modern ? body.transactionInfo.stoppedReason : body.reason
          assert.equal(reason === 'Remote', !full)
          if (modern) assert.equal(body.triggerReason === 'RemoteStop', !full)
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
  const common = { stackLevel: 200, chargingProfilePurpose: 'TxDefaultProfile', chargingProfileKind: 'Relative' }
  const body = modern
    ? { evseId: 1, chargingProfile: { ...common, id: 1, chargingSchedule: [{ ...schedule, id: 1 }] } }
    : { connectorId: 0, csChargingProfiles: { ...common, chargingProfileId: 1, chargingSchedule: schedule } }
  station.receive(JSON.stringify([2, 'profile', 'SetChargingProfile', body]))
  sync()
  function restore() {
    const saved = { company: company.checkpoint(), station: station.checkpoint(company), cpo: cpo.checkpoint(company) }
    const before = company.advance(0)
    for (const [adapter, raw] of [[OcppStation, saved.station], [OcpiCpo, saved.cpo]]) {
      const future = JSON.parse(raw)
      future.format++
      assert.throws(() => adapter.restore(company, JSON.stringify(future)), /checkpoint version .*expected/)
      assert.equal(company.advance(0), before)
    }
    station.free()
    cpo.free()
    company.free()
    company = GameCompany.restore(saved.company)
    const badStation = JSON.parse(saved.station)
    badStation.station.clock.epoch = wrong
    const badCpo = JSON.parse(saved.cpo)
    badCpo.clock.epoch = wrong
    assert.throws(() => OcppStation.restore(company, JSON.stringify(badStation)))
    assert.throws(() => OcpiCpo.restore(company, JSON.stringify(badCpo)))
    station = OcppStation.restore(company, saved.station)
    cpo = OcpiCpo.restore(company, saved.cpo)
  }
  function release() {
    cpo.free()
    station.free()
    company.free()
  }
  if (full) {
    const hz = JSON.parse(company.clock()).hz
    const midnight = 900 * hz
    const restarts = new Set([301 * hz, midnight - 1, midnight, midnight + 1, 1400 * hz])
    let chargingSeconds = 0
    for (let tick = 2; tick <= 1920 * hz && !ends; tick++) {
      company.step(1)
      sync()
      if (restarts.delete(tick)) restore()
      if (tick % hz) continue
      const frame = JSON.parse(company.advance(0))
      const now = origin + tick * 1000 / hz
      assert.equal(Date.parse(frame.clock.utc), now)
      assert.equal(frame.company.game.ledger.current_date, new Date(now).toISOString().slice(0, 10))
      const outlet = frame.sites[0].outlets[0]
      assert.ok(outlet.kw <= 40.001)
      if (outlet.kw > 0) chargingSeconds++
    }
    assert.equal(restarts.size, 0)
    assert.ok(Math.abs(chargingSeconds - 1800) <= 1)
    assert.ok(samples > 0)
    assert.deepEqual([starts, ends], [1, 1])
    assert.equal(JSON.parse(company.advance(0)).delivered_wh, 20000)
    assert.deepEqual(request('cdrs').data.map(cdr => cdr.total_energy), [20])
    assert.equal(delivered.filter(m => m.path === 'cdrs').length, 1)
    console.log(version, '20 kWh at 40 kW across UTC midnight and five restores passed')
    return release()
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
  const response = request('sessions')
  assert.equal(Date.parse(response.timestamp), Date.parse(JSON.parse(company.clock()).utc))
  const [session] = response.data
  assert.ok(Date.parse(session.start_date_time) >= Date.parse(epoch))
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
  release()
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
