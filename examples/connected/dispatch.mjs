// Private Node host. Ask KWT for a driver by connector, start the charge over
// OCPP, break the charger and bring it back. All protocol messages are local
// fixtures. No credentials or sockets.
import assert from 'node:assert/strict'
import {
  ChargerStatus, CommandStatus, ConnectorStandard, createCompany, dispatchDriver, FaultRecovery, FaultType,
  injectFault, Layout, OcppAction, OcppMessageType, OcppVersion, readClock, readFaultCatalog, readFaults,
  readVehicleCatalog, receiveOcpp, takeOcpp, TICK_HZ,
} from './runtime.mjs'
import { ProtocolGroup } from './protocol-group.mjs'

const connector = ConnectorStandard.J1772

// The catalog comes from KWT's own models and plug-in rule.
const fits = readVehicleCatalog().filter(spec => spec.connectors.includes(connector))
console.log(fits.length, 'models take', connector + ':', fits.map(spec => spec.model).join(', '))

const sites = [{
  site: 1, layout: Layout.FirstStreet, seed: 42, arrivals_until: 0, supervised: true, random_faults: false,
}]

for (const version of Object.values(OcppVersion)) {
  console.log('Running', version)
  const company = createCompany({ networkId: 'demo', epoch: '2027-01-01T08:00:00Z', sites })
  const group = ProtocolGroup.attach(company, { ocpp: version })
  // The CSMS starts every charge itself, so no station asks to authorize.
  for (const station of group.stations) station.external_admission(true)

  const tick = () => readClock(company).tick
  const site = () => JSON.parse(company.advance(0)).sites[0]
  // The station identity spells the serial as a string.
  const serial = station => Number(JSON.parse(station.identity()).charger.serial)

  // Answer each station as a minimal CSMS. OCPP 1.6 assigns the transaction
  // ID here. In 2.0.1 the station supplies it in the TransactionEvent.
  function reply(station, [, id, action]) {
    let result = {}
    if (action === OcppAction.BootNotification) {
      result = { status: 'Accepted', interval: 300, currentTime: readClock(company).utc }
    }
    if (action === OcppAction.Heartbeat) result = { currentTime: readClock(company).utc }
    if (action === OcppAction.StartTransaction) result = { transactionId: 1, idTagInfo: { status: 'Accepted' } }
    receiveOcpp(station, [OcppMessageType.CallResult, id, result])
  }

  function pump() {
    for (let round = 0; round < 100; round++) {
      let busy = false
      group.sync()
      for (const station of group.stations) {
        for (const { id } of group.take(station)) {
          const outcome = group.execute(station, id, true)
          assert.notEqual(outcome.status, CommandStatus.Rejected, outcome.reason)
          group.complete(station, id)
          busy = true
        }
        for (const frame of takeOcpp(station)) {
          busy = true
          const [kind, , action, payload] = frame
          const sample = action === OcppAction.MeterValues || payload?.eventType === 'Updated'
          if (!sample && action !== OcppAction.Heartbeat) {
            console.log(tick(), 'charger', serial(station), kind === OcppMessageType.Call ? 'sends' : 'replies',
              JSON.stringify(frame))
          }
          if (kind === OcppMessageType.Call) reply(station, frame)
        }
      }
      if (!busy) return
    }
    assert.fail('OCPP messages did not settle at tick ' + tick())
  }

  // Step one simulated second at a time, then exchange messages.
  function until(condition, seconds = 4 * 3600) {
    for (let i = 0; i < seconds; i++) {
      company.step(TICK_HZ)
      pump()
      if (condition()) return
    }
    assert.fail('waited too long at tick ' + tick())
  }

  for (const station of group.stations) station.connected()
  pump()

  // KWT chooses a compatible car and sets the driver's patience. A small
  // energy request keeps this example quick. Omit it for a typical visit.
  // The visit ID is unique within this demo company. Reuse it for a retry.
  const visit = 'guest'
  const sent = dispatchDriver(company, {
    tick: tick() + TICK_HZ, location: 1, visit, connector, energy_kwh: 0.5,
  })
  assert.equal(sent.status, CommandStatus.Applied)
  assert.ok(sent.arrival.site_compatible)
  console.log(tick(), 'dispatched', JSON.stringify(sent.arrival.arrival))

  // The car picks a free charger that takes it, parks and plugs in.
  until(() => site().outlets.some(o => o.awaiting_admission && o.contact?.visit === visit))
  const charger = site().visits[visit].charger_id
  const station = group.stations.find(s => serial(s) === charger.serial)
  const outlet = () => site().outlets.find(o => o.charger_id.serial === charger.serial)
  const start = version === OcppVersion.V201
    ? [OcppAction.RequestStartTransaction, { evseId: 1, remoteStartId: 1, idToken: { idToken: 'HOST', type: 'Central' } }]
    : [OcppAction.RemoteStartTransaction, { connectorId: 1, idTag: 'HOST' }]
  console.log(tick(), 'csms starts charger', charger.serial, 'with', start[0])
  receiveOcpp(station, [OcppMessageType.Call, 'start', ...start])
  until(() => outlet().wh > 0)
  console.log(tick(), 'charging at', outlet().kw, 'kW')

  // The fault catalog says what a fault stops, how it clears and the OCPP
  // codes the station sends. A payment fault leaves the power path alone, so
  // this car still finishes, and a restart clears it.
  const spec = readFaultCatalog().find(entry => entry.kind === FaultType.PaymentError)
  assert.equal(spec.stops_charging, false)
  assert.equal(spec.recovery, FaultRecovery.Restart)
  console.log(spec.name + ': clears by', spec.recovery, '- OCPP 1.6', spec.ocpp16.error_code,
    '- 2.0.1', spec.ocpp201.component + '/' + spec.ocpp201.variable)
  const fault = { tick: tick() + 10 * TICK_HZ, charger, fault: spec.kind }
  assert.equal(injectFault(company, fault).status, CommandStatus.Applied)
  until(() => outlet().active_fault === spec.kind)
  assert.ok(outlet().charging)
  console.log(tick(), 'fault on charger', charger.serial + ':', JSON.stringify(readFaults(company)))
  until(() => !site().visits[visit])
  assert.equal(outlet().receipts, 1)
  assert.equal(outlet().active_fault, spec.kind)
  assert.ok(Math.abs(outlet().wh - 500) <= 1)
  console.log(tick(), 'the driver left, the fault is still', outlet().active_fault)

  // A remote restart clears a software fault. A HardRestart fault needs an
  // immediate reset. With random faults enabled a restart can fail, so
  // check the fault after it ends. Without OCPP, the host
  // would call restartCharger(company, charger) instead.
  for (let attempt = 1; outlet().active_fault; attempt++) {
    assert.ok(attempt <= 5, 'restarts did not clear the fault')
    const reset = version === OcppVersion.V201 ? { type: 'Immediate' } : { type: 'Hard' }
    console.log(tick(), 'csms restarts charger', charger.serial, 'with Reset', JSON.stringify(reset))
    receiveOcpp(station, [OcppMessageType.Call, 'reset-' + attempt, OcppAction.Reset, reset])
    until(() => outlet().restart)
    until(() => !outlet().restart)
  }
  assert.equal(outlet().status, ChargerStatus.Available)
  assert.equal(outlet().receipts, 1)
  assert.deepEqual(readFaults(company), [])
  console.log(tick(), 'recovered: charger', charger.serial, 'is', outlet().status)
  group.free()
}
