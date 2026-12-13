// Runs from an offline install, with two deterministic networks and one
// pair of simulated external peers. All local counters intentionally match.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { GameCompany, OcppStation, OcpiCpo, ProtocolRoutes } from '@kwt/host/node'

const assignments = ['E01', 'W01'].map(code => ({
  code, network: 'tenant ' + code, csms: 'central', emsp: 'roaming',
  callbacks: ['https://partner.invalid/' + code + '/result'],
}))
const epoch = '2027-12-31T12:00:00Z'
const ack = { status_code: 1000 }

class Network {
  constructor(t, routes, assignment, version, layout = 'Express') {
    this.assignment = assignment
    this.routes = routes
    this.version = version
    this.sent = []
    this.company = GameCompany.with_epoch(assignment.network, epoch, JSON.stringify([{
      site: 1, layout, start: 43200, seed: 42, supervised: true,
      traffic_profile: 'accelerated', random_faults: false, arrivals_until: 1,
    }]))
    this.company.step(1)
    this.cpo = new OcpiCpo(this.company, JSON.stringify({ network_code: assignment.code }))
    this.station = this.stationFor(this.equipment()[0])
    this.open()
    this.station.connected()
    t.after(() => this.free())
  }

  equipment() { return JSON.parse(this.company.equipment()) }
  stationFor({ id }) { return new OcppStation(this.company, JSON.stringify(id), this.version) }

  open() {
    const { network, code, csms, emsp } = this.assignment
    this.ocpi = this.routes.open(network, emsp, 'OCPI-' + code, this.cpo)
    const { charger } = JSON.parse(this.station.identity())
    this.ocpp = this.routes.open(network, csms, ['OCPP', code, charger.location, charger.serial].join('-'), this.station)
  }

  request(path, options) {
    return this.routes.receive(this.ocpi, this.ocpi.endpoint, { method: 'GET', path, ...options }).body.data
  }

  act(action, installation = 0) {
    return this.company.apply(JSON.stringify({
      network_id: this.assignment.network, site: 1, installation, action,
    }))
  }

  stop(id, callback = this.assignment.callbacks[0], request = 'stop') {
    return this.request('commands/STOP_SESSION', {
      method: 'POST', request_id: request, body: { session_id: id, response_url: callback },
    }).result
  }

  save() {
    return [this.company.checkpoint(), this.station.checkpoint(this.company), this.cpo.checkpoint(this.company)]
  }

  restore() {
    const [company, station, cpo] = this.save()
    this.free()
    this.company = GameCompany.restore(company)
    this.station = OcppStation.restore(this.company, station)
    this.cpo = OcpiCpo.restore(this.company, cpo)
    this.open()
  }

  free() {
    this.routes.close(this.ocpp)
    this.routes.close(this.ocpi)
    this.station.free()
    this.cpo.free()
    this.company.free()
  }

  sync() {
    this.station.sync(this.company)
    for (let n = 0; n < 256; n++) {
      const messages = this.station.take_outbound()
      const commands = JSON.parse(this.station.take_commands())
      if (!messages.length && !commands.length) {
        this.cpo.sync(this.company)
        return
      }
      for (const { id, command } of commands) {
        assert.equal(command.network_id, this.assignment.network)
        this.station.command_result(BigInt(id), this.company.operate(JSON.stringify(command)))
      }
      for (const raw of messages) {
        const [kind, id, action, body] = JSON.parse(raw)
        assert.equal(kind, 2)
        this.sent.push({ action, body })
        const accepted = { status: 'Accepted' }
        const currentTime = JSON.parse(this.company.clock()).utc
        let reply = {}
        if (action === 'BootNotification') reply = { ...accepted, interval: 30, currentTime }
        if (action === 'Heartbeat') reply = { currentTime }
        if (action === 'Authorize') reply = this.version === 'ocpp1.6' ? { idTagInfo: accepted } : { idTokenInfo: accepted }
        if (action === 'StartTransaction') {
          this.transaction = 73
          reply = { transactionId: this.transaction, idTagInfo: accepted }
        }
        if (body.eventType === 'Started') this.transaction = body.transactionInfo.transactionId
        this.routes.receive(this.ocpp, this.ocpp.endpoint, [3, id, reply])
      }
      this.station.sync(this.company)
    }
    assert.fail('station did not settle')
  }

  until(predicate) {
    this.sync()
    for (let i = 0; i < 120; i++) {
      if (predicate()) return
      for (let j = 0; j < 30; j++) {
        this.company.step(1)
        this.sync()
      }
    }
    assert.fail('expected physical transition did not occur')
  }
}


for (const version of ['ocpp1.6', 'ocpp2.0.1']) {
  test(version + ' an offline charger reports the session over its next connection', t => {
    const routes = new ProtocolRoutes(assignments)
    const n = new Network(t, routes, assignments[0], version, 'FirstStreet')
    const site = () => JSON.parse(n.company.advance(0)).sites[0]
    const build = (tool, tile) => n.act({ kind: 'build', tool, tile, kit: { finish: 0, swivel: false } }, site().installation)
    const ended = ({ action, body }) => action === 'StopTransaction' || body.eventType === 'Ended'
    n.until(() => site().outlets[0].wh > 0)

    // Busy buildings around the lot drown out the first charger's signal.
    build('AmenityWifiRestrooms', [0, 3])
    build('AmenityWifiRestrooms', [0, 6])
    build('AmenityRestaurant', [5, 0])
    n.until(() => !n.station.reachable())
    assert.ok(n.station.powered() && site().outlets[0].offline)
    const lost = n.ocpp
    routes.close(lost)
    n.station.disconnected()
    assert.throws(() => n.open(), /Offline/)
    const before = n.sent.length
    assert.ok(!n.sent.some(ended))
    const wh = site().outlets[0].wh
    for (let i = 0; i < 65; i++) {
      n.company.step(30)
      n.sync()
    }
    const { session } = site().outlets[0].contact
    const { status } = JSON.parse(n.company.operate(JSON.stringify({
      type: 'operate', network_id: n.assignment.network, operation: { kind: 'stop', session },
    })))
    assert.notEqual(status, 'rejected')
    n.until(() => site().outlets[0].receipts === 1)
    assert.ok(site().outlets[0].wh > wh)
    assert.equal(n.sent.length, before)

    build('Sell', [0, 6])
    n.until(() => n.station.reachable())
    n.open()
    assert.throws(() => routes.receive(lost, lost.endpoint, [3, '1', {}]), /Expired/)
    n.station.connected()
    n.sync()
    const late = n.sent.slice(before)
    const end = late.findIndex(ended)
    assert.ok(end > 0)
    const transaction = version === 'ocpp1.6' ? 'MeterValues' : 'TransactionEvent'
    assert.ok(late.slice(0, end).every(m => m.action === transaction))
    assert.ok(late.slice(end + 1).every(m => ['StatusNotification', 'Heartbeat'].includes(m.action)))
    assert.equal(n.sent.filter(m => m.action === 'BootNotification').length, 1)
    assert.equal(n.sent.filter(ended).length, 1)
  })

  test(version + ' shared peers cannot cross commands, replies or callback grants', t => {
    const routes = new ProtocolRoutes(assignments)
    const [a, b] = assignments.map(row => new Network(t, routes, row, version))
    assert.throws(() => new ProtocolRoutes([assignments[0], { ...assignments[1], code: 'E01' }]))
    assert.throws(() => routes.open('tenant E01', 'other', a.ocpp.endpoint, a.station), /peer/)
    assert.throws(() => routes.open('tenant E01', 'central', a.ocpp.endpoint, b.station), /network/)
    assert.throws(() => routes.receive(a.ocpp, b.ocpp.endpoint, [3, '1', {}]), /wrong endpoint/)
    const [first, second] = [a, b].map(n => {
      n.until(() => n.request('sessions')[0]?.kwh > 0 && n.transaction !== undefined)
      return n.request('sessions')[0]
    })
    assert.equal(a.transaction, b.transaction)
    assert.notEqual(a.ocpp.endpoint, b.ocpp.endpoint)
    assert.equal(first.party_id, second.party_id)
    assert.equal(first.country_code, second.country_code)
    assert.equal(first.connector_id, second.connector_id)
    assert.notEqual(first.id, second.id)
    assert.notEqual(first.location_id, second.location_id)
    assert.notEqual(first.evse_uid, second.evse_uid)
    const deliveries = routes.deliveries(a.ocpi)
    const other = routes.deliveries(b.ocpi)
    assert.equal(deliveries[0].message.id, other[0].message.id)
    const before = b.save()
    assert.throws(() => OcppStation.restore(b.company, a.save()[1]))
    assert.throws(() => OcpiCpo.restore(b.company, a.save()[2]))
    assert.throws(() => routes.acknowledge(b.ocpi, deliveries[0], ack), /endpoint/)
    assert.throws(() => b.stop(second.id, assignments[0].callbacks[0]), /callback/)
    assert.throws(() => routes.receive(b.ocpi, b.ocpi.endpoint, {
      method: 'GET', path: 'chargingprofiles/' + second.id,
      query: { response_url: 'https://elsewhere.invalid/' },
    }), /callback/)
    assert.deepEqual(b.save(), before)
    assert.equal(b.stop(first.id, undefined, 'misrouted'), 'UNKNOWN_SESSION')
    assert.equal(b.cpo.take_commands(), '[]')
    for (const n of [a, b]) {
      const stale = n.ocpi
      n.restore()
      assert.throws(() => routes.receive(stale, stale.endpoint, { method: 'GET', path: 'sessions' }), /Expired/)
      for (const delivery of n === a ? deliveries : other) routes.acknowledge(n.ocpi, delivery, ack)
    }
    const undisturbed = b.save()
    for (const [n, session] of [[a, first], [b, second]]) {
      assert.equal(n.stop(session.id), 'ACCEPTED')
      const [pending] = JSON.parse(n.cpo.take_commands())
      n.restore()
      const command = JSON.stringify(pending.command)
      if (n === a) assert.equal(JSON.parse(b.company.operate(command)).status, 'rejected')
      n.cpo.command_result(BigInt(pending.id), n.company.operate(command))
      n.until(() => n.request('cdrs').length === 1)
      const [bill] = n.request('cdrs')
      assert.equal(bill.session_id, session.id)
      assert.equal(bill.cdr_location.evse_uid, session.evse_uid)
      const sent = routes.deliveries(n.ocpi)
      const [callback] = n.assignment.callbacks
      assert.deepEqual(sent.filter(d => d.message.path === callback).map(d => d.message.body.result), ['ACCEPTED'])
      assert.equal(sent.filter(d => d.message.path === 'cdrs').length, 1)
      n.restore()
      for (const delivery of sent) routes.acknowledge(n.ocpi, delivery, ack)
      assert.equal(n.stop(session.id, undefined, 'late'), 'UNKNOWN_SESSION')
      assert.deepEqual(routes.deliveries(n.ocpi), [])
      if (n === a) assert.deepEqual(b.save(), undisturbed)
    }
    // Endpoints survive a software upgrade. Replacing the cabinet, even
    // at the same coordinates, issues a new serial and retires the old route.
    const west = b.save()
    const action = (change, installation) => a.act(change, installation)
    const installed = a.equipment()
    const [removed, retained] = installed
    const evses = a.request('locations')[0].evses
    action({ kind: 'upgrade', id: 'DynamicPricing' })
    a.sync()
    assert.deepEqual(a.equipment(), installed)
    const build = { kind: 'build', tile: removed.pad, kit: { finish: 0, swivel: false } }
    // Releasing the lead precedes the car clearing the pad.
    a.until(() => Object.keys(JSON.parse(a.company.advance(0)).sites[0].visits).length === 0)
    action({ ...build, tool: 'Sell' })
    action({ ...build, tool: 'ChargerDCFC50' }, 1)
    a.station.sync(a.company)
    a.cpo.sync(a.company)
    // The sold charger still says goodbye on its old connection.
    assert.ok(a.station.is_retired() && a.station.reachable())
    a.sync()
    assert.deepEqual(a.sent.slice(-2).map(({ body }) => body.status ?? body.connectorStatus),
      ['Unavailable', 'Unavailable'])
    assert.ok(!a.station.reachable())
    const [same, replacement] = a.equipment()
    assert.deepEqual(same, retained)
    assert.deepEqual(replacement.pad, removed.pad)
    assert.notEqual(replacement.id.serial, removed.id.serial)
    const previous = a.ocpp
    const delayed = [2, 'old', version === 'ocpp1.6' ? 'RemoteStopTransaction' : 'RequestStopTransaction',
      { transactionId: a.transaction }]
    assert.throws(() => routes.receive(previous, previous.endpoint, delayed), /Expired/)
    const retired = a.station.checkpoint(a.company)
    a.station.free()
    a.station = a.stationFor(replacement)
    a.open()
    a.station.connected()
    a.sync()
    a.restore()
    const old = OcppStation.restore(a.company, retired)
    assert.ok(old.is_retired())
    assert.throws(() => routes.open(a.assignment.network, a.assignment.csms, previous.endpoint, old), /Inactive/)
    old.free()
    const entries = a.request('locations')[0].evses
    assert.equal(entries.length, 3)
    assert.equal(entries.find(e => e.uid === first.evse_uid).status, 'REMOVED')
    assert.ok(entries.some(e => e.uid === evses[1].uid && e.status !== 'REMOVED'))
    assert.equal(new Set(entries.map(e => e.uid)).size, 3)
    const checkpoint = a.company.checkpoint()
    assert.throws(() => routes.receive(previous, a.ocpp.endpoint, delayed), /Expired/)
    routes.receive(a.ocpp, a.ocpp.endpoint, delayed)
    const [result] = a.station.take_outbound().map(JSON.parse)
    assert.equal(result[2].status, 'Rejected')
    assert.equal(a.station.take_commands(), '[]')
    assert.equal(a.stop(first.id, undefined, 'replacement'), 'UNKNOWN_SESSION')
    assert.equal(a.company.checkpoint(), checkpoint)
    assert.deepEqual(b.save(), west)
  })
}
