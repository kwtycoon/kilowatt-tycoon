import assert from 'node:assert/strict'
import { once } from 'node:events'
import { CommandStatus, OcppAction, OcppVersion } from '@kwt/host/contract'

// Step only after each socket has finished its current turn. The peer runs
// on wall time. Delivery, profile changes and heartbeats use company time.
export class Link {
  constructor(group, adapter, routes, csms) {
    this.group = group
    this.station = adapter
    this.routes = routes
    this.csms = csms
    const identity = JSON.parse(adapter.identity())
    this.charger = identity.charger
    this.name = 'OCPP-E01-' + this.charger.location + '-' + this.charger.serial
    this.version = identity.protocol
    this.frames = []
  }

  async open() {
    const socket = this.socket = new WebSocket('ws://127.0.0.1:' + this.csms.port + '/' + this.name, this.version)
    await once(socket, 'open', { signal: AbortSignal.timeout(5000) })
    assert.equal(socket.protocol, this.version)
    this.grant = this.routes.open('interop', 'everest', this.name, this.station)
    this.lost = false
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(data)
      const waiting = this.station.in_flight()
      this.routes.receive(this.grant, this.name, message)
      if (message[0] !== 2) {
        const call = JSON.parse(waiting)
        assert.equal(call[1], message[1])
        // The pinned EVerest CSMS handles NotifyChargingLimit but has no
        // handler for its companion clear notification. Deliver the actual
        // CALLERROR to the station above and retain it separately from replies.
        if (message[0] === 4) {
          assert.ok(this.modern && call[2] === OcppAction.ClearedChargingLimit, JSON.stringify(message))
          assert.equal(message[2], 'NotImplemented')
          assert.deepEqual(call[3], { evseId: 1, chargingLimitSource: 'Other' })
          this.frames.push({ action: call[2], body: call[3], error: message[2] })
        } else {
          assert.equal(message[0], 3, JSON.stringify(message))
          this.frames.push({ action: call[2], body: call[3], reply: message[2] })
        }
      }
      this.flush()
    }
    this.station.connected()
    await this.settle()
  }

  // Keep the socket open exactly as long as the charger can use it. One
  // that the test closed stays closed until it opens a new one.
  async follow() {
    this.station.sync(this.group.company)
    if (this.lost && this.station.reachable()) await this.open()
    if (this.socket.readyState === WebSocket.OPEN) await this.settle()
    if (!this.station.reachable() && this.socket.readyState === WebSocket.OPEN) {
      await this.close()
      this.lost = true
    }
  }

  async close() {
    if (!this.socket || this.socket.readyState === WebSocket.CLOSED) return
    const closed = once(this.socket, 'close', { signal: AbortSignal.timeout(5000) })
    this.routes.close(this.grant)
    this.station.disconnected()
    this.socket.close()
    await closed
  }

  flush() {
    const station = this.station
    for (let n = 0; n < 16; n++) {
      station.sync(this.group.company)
      const pending = this.group.take(station)
      for (const { id, command } of pending) {
        assert.equal(command.network_id, 'interop')
        const outcome = this.group.execute(station, id, true)
        assert.notEqual(outcome.status, CommandStatus.Rejected, JSON.stringify(outcome))
        this.group.complete(station, id)
      }
      for (const frame of station.take_outbound()) this.socket.send(frame)
      if (pending.length === 0) return
    }
    throw new Error('Unsettled commands from ' + this.name)
  }

  async settle() {
    this.flush()
    while (this.station.in_flight()) {
      await once(this.socket, 'message', { signal: AbortSignal.timeout(10000) })
    }
  }

  async control(action, payload) {
    const reply = await this.csms.call({ endpoint: this.name, action, payload })
    const status = reply.set_variable_result?.[0].attribute_status ?? reply.status
    assert.equal(status, 'Accepted', JSON.stringify({ action, reply }))
    await this.settle()
  }

  get modern() { return this.version === OcppVersion.V201 }

  async limit(kw) {
    if (kw === null) return this.control(OcppAction.ClearChargingProfile, this.modern ? { chargingProfileId: 3 } : { id: 3 })
    const schedule = { chargingRateUnit: 'W', chargingSchedulePeriod: [{ startPeriod: 0, limit: kw * 1000 }] }
    const profile = { stackLevel: 100, chargingProfileKind: 'Relative', chargingProfilePurpose: 'TxDefaultProfile' }
    return this.control(OcppAction.SetChargingProfile, this.modern
      ? { evseId: 1, chargingProfile: { ...profile, id: 3, chargingSchedule: [{ ...schedule, id: 1 }] } }
      : { connectorId: 0, csChargingProfiles: { ...profile, chargingProfileId: 3, chargingSchedule: schedule } })
  }

  async available(online) {
    const status = online ? 'Operative' : 'Inoperative'
    return this.control(OcppAction.ChangeAvailability, this.modern
      ? { operationalStatus: status, evse: { id: 1 } }
      : { type: status, connectorId: 0 })
  }

  async block(visit) {
    const token = 'blocked'
    this.station.bind_token(token, visit)
    if (this.modern) {
      await this.control(OcppAction.SetVariables, { setVariableData: [{
        attributeValue: 'true', component: { name: 'AuthCtrlr' }, variable: { name: 'LocalPreAuthorize' },
      }] })
    } else await this.control(OcppAction.ChangeConfiguration, { key: 'LocalPreAuthorize', value: 'true' })
    const info = { status: 'Blocked' }
    await this.control(OcppAction.SendLocalList, {
      updateType: 'Full',
      ...(this.modern ? { versionNumber: 1 } : { listVersion: 1 }),
      localAuthorizationList: [this.modern
        ? { idToken: { type: 'Local', idToken: token }, idTokenInfo: info }
        : { idTag: token, idTagInfo: info }],
    })
  }

  get transaction() {
    const frame = this.frames.find(f => f.action === 'StartTransaction' || f.body.eventType === 'Started')
    return this.modern ? frame.body.transactionInfo.transactionId : frame.reply.transactionId
  }

  stop() {
    return this.control(this.modern ? OcppAction.RequestStopTransaction : OcppAction.RemoteStopTransaction, { transactionId: this.transaction })
  }
}
