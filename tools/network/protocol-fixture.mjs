// Integration tests use the package exactly as an embedding application does.
// This local peer lets a test withhold a particular response at a tick boundary.
import assert from 'node:assert/strict'
import { GameCompany, OcpiCpo, OcppStation, ProtocolGroup } from '@kwt/host/node'

export const versions = ['ocpp1.6', 'ocpp2.0.1']
export const callback = 'https://partner.invalid/command'
export const accepted = { status: 'Accepted' }

export class Visit {
  constructor(t, version, { admission, ...options } = {}, epoch = '2027-12-31T23:59:10Z') {
    this.version = version
    this.modern = version === versions[1]
    this.messages = []
    this.results = new Map()
    this.central = 702
    const config = {
      site: 1, layout: 'Express', seed: 42, traffic_profile: 'accelerated', arrivals_until: 1,
      supervised: true, admission_timeout_ticks: 300, ...options,
    }
    const company = GameCompany.with_epoch('trial', epoch, JSON.stringify([config]))
    company.step(1)
    if (admission) {
      this.group = ProtocolGroup.attach(company, { ocpp: version, admission })
    } else {
      const cabinet = JSON.parse(company.equipment())[0].id
      const station = new OcppStation(company, JSON.stringify(cabinet), version)
      this.group = new ProtocolGroup(company, [station], new OcpiCpo(company, '{}'))
    }
    t.after(() => this.group.free())
    this.station.connected()
  }

  get company() { return this.group.company }
  get station() { return this.group.stations[0] }
  get cpo() { return this.group.cpo }
  get clock() { return JSON.parse(this.company.clock()) }
  get frame() { return JSON.parse(this.company.advance(0)) }
  get outlet() { return this.frame.sites[0].outlets[0] }
  get transaction() { return this.modern ? this.localId : this.central }

  request(path, options = {}) {
    return JSON.parse(this.cpo.handle_request(JSON.stringify({ method: 'GET', path, ...options })))
  }

  data(path) {
    const { body } = this.request(path)
    assert.equal(body.status_code, 1000)
    return body.data
  }

  operate(operation) {
    return JSON.parse(this.company.operate(JSON.stringify({ type: 'operate', network_id: 'trial', operation })))
  }

  restore(saved = this.group.checkpoint(), connected = true) {
    const { group } = ProtocolGroup.restore(saved)
    this.group.free()
    this.group = group
    this.station.disconnected()
    if (connected) this.station.connected()
  }

  service(endpoint) {
    const commands = this.group.take(endpoint)
    for (const { id, command } of commands) {
      assert.equal(command.network_id, 'trial')
      const outcome = this.group.execute(endpoint, id, true)
      assert.notEqual(outcome.status, 'rejected', JSON.stringify({ command, outcome }))
      this.group.complete(endpoint, id)
    }
    return commands.length
  }

  reply([, id, action, payload]) {
    let result = {}
    if (action === 'BootNotification') result = { ...accepted, interval: 30, currentTime: this.clock.utc }
    if (action === 'Heartbeat') result = { currentTime: this.clock.utc }
    if (action === 'Authorize') result = this.modern ? { idTokenInfo: accepted } : { idTagInfo: accepted }
    if (action === 'StartTransaction') result = { transactionId: this.central, idTagInfo: accepted }
    if (payload.eventType === 'Started') this.localId = payload.transactionInfo.transactionId
    this.station.receive(JSON.stringify([3, id, result]))
  }

  // A held call stays in the adapter until the test resolves its original ID.
  pump(hold = () => false) {
    for (let cycle = 0; cycle < 256; cycle++) {
      this.group.sync()
      const work = this.service(this.station) + this.service(this.cpo)
      const frames = this.station.take_outbound().map(JSON.parse)
      if (!work && !frames.length) return
      for (const frame of frames) {
        const [kind, id, action] = frame
        if (kind === 3) {
          assert.ok(!this.results.has(id))
          this.results.set(id, action)
          continue
        }
        assert.equal(kind, 2, JSON.stringify(frame))
        this.messages.push(frame)
        if (hold(frame)) return frame
        this.reply(frame)
      }
    }
    assert.fail('protocol exchange did not settle')
  }

  step(ticks) {
    for (let i = 0; i < ticks; i++) {
      this.company.step(1)
      this.pump()
    }
  }

  until(predicate, maxSeconds = 160) {
    this.pump()
    for (let i = 0; i < maxSeconds; i++) {
      if (predicate()) return
      this.step(30)
    }
    assert.fail('expected transition missing at tick ' + this.clock.tick)
  }

  hold(match) {
    for (let i = 0; i < 6000; i++) {
      const frame = this.pump(match)
      if (frame) return frame
      this.company.step(1)
    }
    assert.fail('missing call')
  }

  call(id, action, body) {
    this.station.receive(JSON.stringify([2, id, action, body]))
    this.pump()
    return this.results.get(id)
  }

  profile(kw, duration) {
    const schedule = {
      duration, chargingRateUnit: 'W',
      chargingSchedulePeriod: [{ startPeriod: 0, limit: kw * 1000 }],
    }
    const profile = { stackLevel: 100, chargingProfilePurpose: 'TxDefaultProfile', chargingProfileKind: 'Relative' }
    const body = this.modern
      ? { evseId: 1, chargingProfile: { ...profile, id: 3, chargingSchedule: [{ ...schedule, id: 1 }] } }
      : { connectorId: 0, csChargingProfiles: { ...profile, chargingProfileId: 3, chargingSchedule: schedule } }
    assert.equal(this.call('cap', 'SetChargingProfile', body).status, 'Accepted')
  }
}

export const starts = ([, , action, body]) => action === 'StartTransaction' || body.eventType === 'Started'
export const ends = ([, , action, body]) => action === 'StopTransaction' || body.eventType === 'Ended'

export const longVisit = {
  seed: 3,
  traffic_profile: { custom: {
    arrivals_per_day: 86400, hourly_weights: Array(24).fill(1),
    dc_kwh: [20, 20], dc_minutes: [10, 10],
  } },
}
