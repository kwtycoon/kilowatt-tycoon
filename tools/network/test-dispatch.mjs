// Trusted host dispatch of a driver or the technician, through the public SDK.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  approveReturnVisit, ArrivalRefusal, CommandStatus, ConnectorStandard, configureScenario, createCompany, dispatchDriver,
  dispatchTechnician, FaultCover, FaultPart, FaultRecovery, FaultRefusal, FaultType, GameCompany, injectFault, Layout,
  PatienceLevel, readClock, readEquipment, readFaultCatalog, readFaults, readReport, readVehicleCatalog, RepairRefusal,
  ResetMode, restartCharger, TICK_HZ, TrafficProfile, VehicleType,
} from '@kwt/host/node'

const site = { site: 1, layout: Layout.Express, traffic_profile: TrafficProfile.Accelerated, arrivals_until: 0 }
const options = { networkId: 'depot', epoch: '2027-01-01T00:00:00Z', sites: [site] }
const snapshot = company => JSON.parse(company.advance(0))

test('a trusted host adds a driver to a running company', () => {
  const company = createCompany(options)
  company.step(TICK_HZ)
  const arrival = {
    tick: 2 * TICK_HZ, location: 1, visit: 'guest', energy_kwh: 0.5,
    patience: PatienceLevel.High, vehicle: VehicleType.Sedan, inlet: ConnectorStandard.Ccs1,
  }
  assert.equal(dispatchDriver(company, arrival).status, CommandStatus.Applied)
  assert.equal(dispatchDriver(company, arrival).status, CommandStatus.Applied)
  const conflict = dispatchDriver(company, { ...arrival, energy_kwh: 0.6 })
  assert.deepEqual([conflict.status, conflict.reason], [CommandStatus.Rejected, ArrivalRefusal.DuplicateVisit])
  const late = dispatchDriver(company, { ...arrival, visit: 'late', tick: TICK_HZ })
  assert.equal(late.reason, ArrivalRefusal.PastTick)
  const big = dispatchDriver(company, { ...arrival, visit: 'big', energy_kwh: 500 })
  assert.equal(big.reason, ArrivalRefusal.AboveBattery)
  // A queued arrival survives a checkpoint. The step that completes its tick drives the car in.
  const restored = GameCompany.restore(company.checkpoint())
  assert.equal(dispatchDriver(restored, arrival).status, CommandStatus.Applied)
  restored.step(TICK_HZ - 1)
  assert.ok(!('guest' in snapshot(restored).sites[0].visits))
  restored.step(1)
  assert.ok('guest' in snapshot(restored).sites[0].visits)
  restored.free()
  company.free()
})

test('a trusted host sends the technician to an open incident', () => {
  const company = createCompany(options)
  const charger = readEquipment(company)[0].id
  configureScenario(company, {
    faults: [{ tick: 1, charger, fault: FaultType.GroundFault }],
    technician: { available_from: 1, available_until: 600 * TICK_HZ, travel_ticks: 3 * TICK_HZ, repair_ticks: 3 * TICK_HZ },
  })
  company.step(1)
  const incident = snapshot(company).sites[0].incidents[0]
  assert.equal(typeof incident, 'number')
  assert.throws(() => dispatchTechnician(company, { charger, incident, window: [0] }), TypeError)
  assert.throws(() => dispatchTechnician(company, { charger, incident, window: Array(2) }), RangeError)
  assert.throws(() => dispatchTechnician(company, { charger, incident, eta: 0 }), TypeError)
  assert.equal(dispatchTechnician(company, { charger, incident }).status, CommandStatus.Pending)
  const again = dispatchTechnician(company, { charger, incident })
  assert.deepEqual([again.status, again.reason], [CommandStatus.Rejected, RepairRefusal.AlreadyScheduled])
  for (let second = 0; second < 120; second++) company.step(TICK_HZ)
  assert.equal(snapshot(company).sites[0].incidents[0], null)
  assert.equal(readReport(company).technician.travel_ticks, 3 * TICK_HZ)
  company.free()
})

test('a trusted host books the technician in a window', () => {
  const company = createCompany(options)
  const charger = readEquipment(company)[0].id
  configureScenario(company, {
    faults: [{ tick: 1, charger, fault: FaultType.GroundFault }],
    technician: { available_from: 1, available_until: 600 * TICK_HZ, travel_ticks: 3 * TICK_HZ, repair_ticks: 3 * TICK_HZ },
  })
  company.step(1)
  const [{ incident }] = readFaults(company)
  const now = readClock(company).tick
  const refusal = request => dispatchTechnician(company, request).reason
  assert.equal(refusal({ charger, incident: incident + 1 }), RepairRefusal.UnknownIncident)
  assert.equal(refusal({ charger: { ...charger, serial: charger.serial + 1000 }, incident }), RepairRefusal.UnknownCharger)
  assert.equal(refusal({ charger, incident, window: [now + 2, now + 1] }), RepairRefusal.InvalidWindow)
  assert.equal(refusal({ charger, incident, window: [0, now - 1] }), RepairRefusal.InvalidWindow)
  // Nothing failed yet, so there is no return visit to approve.
  const visit = { incident, revision: 0, estimated_cents: 0 }
  assert.equal(approveReturnVisit(company, { charger, visit }).reason, RepairRefusal.NotAwaitingApproval)
  const window = [now + 60 * TICK_HZ, now + 120 * TICK_HZ]
  assert.equal(dispatchTechnician(company, { charger, incident, window }).status, CommandStatus.Pending)
  assert.equal(refusal({ charger, incident, window }), RepairRefusal.AlreadyScheduled)
  const [order] = Object.values(snapshot(company).calendar.orders)
  assert.deepEqual([order.earliest, order.latest], window)
  // The technician sets out to arrive as the window opens, not before.
  for (let second = 0; second < 50; second++) company.step(TICK_HZ)
  assert.equal(readFaults(company).length, 1)
  for (let second = 0; second < 120 && readFaults(company).length; second++) company.step(TICK_HZ)
  assert.deepEqual(readFaults(company), [])
  assert.equal(refusal({ charger, incident }), RepairRefusal.UnknownIncident)
  assert.throws(() => approveReturnVisit(company, { charger, visit: { ...visit, revision: -1 } }), RangeError)
  assert.throws(() => approveReturnVisit(company, { charger, visit: { incident, revision: 1 } }), RangeError)
  assert.throws(() => approveReturnVisit(company, { charger, visit, priority: 1 }), TypeError)
  assert.throws(() => approveReturnVisit(company, { charger }), TypeError)
  company.free()
})

test('a host can approve one high-priority return visit after a restore', () => {
  // This seed fails the first visit and succeeds on the second. A scripted
  // technician always succeeds, so use the station's normal service here.
  const company = createCompany({
    networkId: 'retry', epoch: '2027-05-02T12:00:00Z',
    sites: [{ site: 1, layout: Layout.Express, seed: 6, random_faults: false, arrivals_until: 0 }],
  })
  const charger = readEquipment(company)[0].id
  configureScenario(company, { faults: [{ tick: 1, charger, fault: FaultType.GroundFault }] })
  company.step(TICK_HZ)
  const [{ incident }] = readFaults(company)
  const request = { charger, incident, priority: 200 }
  assert.equal(dispatchTechnician(company, request).status, CommandStatus.Pending)
  for (let second = 0; second < 3000; second++) {
    company.step(TICK_HZ)
    if (second % 30 === 0 && snapshot(company).sites[0].property.return_visits.length) break
  }
  const restored = GameCompany.restore(company.checkpoint())
  company.free()
  const before = snapshot(restored)
  const [visit] = before.sites[0].property.return_visits
  assert.equal(visit.incident, incident)
  assert.ok(visit.estimated_cents > 0)
  assert.equal(dispatchTechnician(restored, request).reason, RepairRefusal.NeedsApproval)
  for (const stale of [{ revision: visit.revision - 1 }, { estimated_cents: visit.estimated_cents + 1 }]) {
    const outcome = approveReturnVisit(restored, { charger, visit: { ...visit, ...stale } })
    assert.deepEqual([outcome.status, outcome.reason], [CommandStatus.Rejected, RepairRefusal.VisitChanged])
  }
  const approval = { charger, visit }
  assert.equal(approveReturnVisit(restored, approval).status, CommandStatus.Pending)
  assert.equal(approveReturnVisit(restored, approval).reason, RepairRefusal.NotAwaitingApproval)
  // The fault can clear while the technician is still on site.
  for (let second = 0; second < 1200; second++) {
    restored.step(TICK_HZ)
    if (second % 30 === 0 && snapshot(restored).postings > before.postings) break
  }
  const after = snapshot(restored)
  const orders = Object.values(after.calendar.orders)
  assert.equal(orders.length, 1)
  assert.equal(orders[0].priority, request.priority)
  assert.equal(orders[0].attempt, 2)
  assert.equal(orders[0].invoice_cents, visit.estimated_cents)
  assert.deepEqual(readFaults(restored), [])
  assert.equal(after.postings, before.postings + 1)
  assert.equal(after.cash_cents, before.cash_cents - visit.estimated_cents)
  restored.free()
})

test('a trusted host injects a fault into a running company', () => {
  const company = createCompany(options)
  company.step(TICK_HZ)
  const charger = readEquipment(company)[0].id
  const fault = { tick: 2 * TICK_HZ, charger, fault: FaultType.PaymentError }
  assert.equal(injectFault(company, fault).status, CommandStatus.Applied)
  assert.equal(injectFault(company, fault).status, CommandStatus.Applied)
  const other = injectFault(company, { ...fault, fault: FaultType.GroundFault })
  assert.deepEqual([other.status, other.reason], [CommandStatus.Rejected, FaultRefusal.Duplicate])
  assert.equal(injectFault(company, { ...fault, tick: TICK_HZ }).reason, FaultRefusal.PastTick)
  // A queued fault survives a checkpoint and happens at its tick.
  const restored = GameCompany.restore(company.checkpoint())
  restored.step(TICK_HZ)
  const raised = JSON.parse(restored.events_since(0n)).events
    .filter(e => e.event.fault_raised)
  assert.deepEqual(raised.map(e => [e.tick, e.event.fault_raised.fault]), [[2 * TICK_HZ, FaultType.PaymentError]])
  restored.free()
  company.free()
})

test('the vehicle catalog drives dispatch by connector', () => {
  const catalog = readVehicleCatalog()
  assert.ok(catalog.some(spec => spec.connectors.includes(ConnectorStandard.J1772)))
  const company = createCompany(options)
  const request = { tick: TICK_HZ, location: 1, visit: 'by-connector', connector: ConnectorStandard.J1772 }
  const sent = dispatchDriver(company, request)
  assert.equal(sent.status, CommandStatus.Applied)
  // KWT fills in every choice, and the car takes the requested connector.
  const { arrival, site_compatible } = sent.arrival
  assert.equal(site_compatible, true)
  const spec = catalog.find(spec => spec.model === arrival.model)
  assert.equal(spec.vehicle, arrival.vehicle)
  assert.ok(spec.connectors.includes(ConnectorStandard.J1772))
  assert.ok(arrival.energy_kwh > 0 && arrival.energy_kwh <= spec.battery_kwh)
  assert.ok(Object.values(PatienceLevel).includes(arrival.patience))
  // The same request on the same seed sends the same driver.
  const again = createCompany(options)
  assert.deepEqual(dispatchDriver(again, request).arrival, sent.arrival)
  // A retry that names fewer fields than the stored driver is the same request.
  assert.equal(dispatchDriver(company, request).status, CommandStatus.Applied)
  again.free()
  company.free()
})

test('dispatch reports connector mismatches', () => {
  const catalog = readVehicleCatalog()
  const company = createCompany(options)
  const request = { tick: TICK_HZ, location: 1 }
  // Express has only CCS1 leads. A NACS-only car still drives in, but cannot charge.
  const nacs = dispatchDriver(company, { ...request, visit: 'nacs', connector: ConnectorStandard.Nacs })
  assert.equal(nacs.status, CommandStatus.Applied)
  assert.equal(nacs.arrival.site_compatible, false)
  // A named model must take the connector with the inlet it is sold with.
  const spec = catalog.find(spec => !spec.connectors.includes(ConnectorStandard.Nacs))
  const named = dispatchDriver(company, {
    ...request, visit: 'named', vehicle: spec.vehicle, model: spec.model, connector: ConnectorStandard.Nacs,
  })
  assert.deepEqual([named.status, named.reason], [CommandStatus.Rejected, ArrivalRefusal.IncompatibleConnector])
  // A class whose models never take the connector, whatever their inlet.
  const takes = (vehicle, connector) => catalog.some(spec =>
    spec.vehicle === vehicle && spec.inlets.some(inlet => inlet.connectors.includes(connector)))
  const [vehicle, connector] = Object.values(VehicleType).flatMap(vehicle => Object.values(ConnectorStandard)
    .filter(connector => catalog.some(spec => spec.vehicle === vehicle) && !takes(vehicle, connector))
    .map(connector => [vehicle, connector]))[0]
  const none = dispatchDriver(company, { ...request, visit: 'none', vehicle, connector })
  assert.deepEqual([none.status, none.reason], [CommandStatus.Rejected, ArrivalRefusal.UnsupportedConnector])
  assert.throws(() => injectFault(company, { tick: TICK_HZ, charger: readEquipment(company)[0].id,
    fault: FaultType.PaymentError, delay: 1 }), TypeError)
  company.free()
})

test('the fault catalog tells a host how each fault clears', () => {
  const catalog = readFaultCatalog()
  assert.deepEqual(catalog.map(entry => entry.kind).sort(), Object.values(FaultType).sort())
  const entry = kind => catalog.find(e => e.kind === kind)
  // The card reader is not in the power path. A restart clears it.
  const payment = entry(FaultType.PaymentError)
  assert.deepEqual([payment.stops_charging, payment.accepts_tokens, payment.recovery, payment.needs_technician],
    [false, true, FaultRecovery.Restart, false])
  assert.equal(entry(FaultType.FirmwareFault).recovery, FaultRecovery.HardRestart)
  assert.equal(entry(FaultType.StuckConnector).recovery, FaultRecovery.Release)
  const theft = entry(FaultType.CableTheft)
  assert.deepEqual([theft.recovery, theft.part, theft.warranty], [FaultRecovery.Repair, FaultPart.StolenLead, FaultCover.Theft])
  assert.deepEqual(theft.ocpp16, { error_code: 'OtherError', vendor_id: 'https://chargex.inl.gov', vendor_error_code: 'CX026' })
  assert.equal(theft.ocpp201.tech_code, 'CX026')
  for (const e of catalog) assert.equal(e.repair_seconds > 0, e.needs_technician)
})

test('refusing a restart preserves the incident and the seeded fault stream', () => {
  const company = createCompany({ ...options, sites: [{ ...site, seed: 42, random_faults: true }] })
  const charger = readEquipment(company)[0].id
  assert.equal(injectFault(company, { tick: 1, charger, fault: FaultType.GroundFault }).status, CommandStatus.Applied)
  company.step(1)
  const [active] = readFaults(company)
  assert.equal(active.fault, FaultType.GroundFault)
  assert.equal(active.restarting, false)
  const saved = company.checkpoint()
  for (const mode of [undefined, ...Object.values(ResetMode)]) {
    assert.equal(restartCharger(company, charger, mode).status, CommandStatus.Rejected)
    assert.deepEqual(readFaults(company), [active])
    assert.ok(company.checkpoint() === saved, 'refused restart changed the company checkpoint')
  }
  company.free()
})

test('a trusted host reads live faults and restarts a charger', () => {
  const company = createCompany(options)
  company.step(TICK_HZ)
  const charger = readEquipment(company)[0].id
  assert.deepEqual(readFaults(company), [])
  assert.equal(injectFault(company, { tick: 2 * TICK_HZ, charger, fault: FaultType.FirmwareFault }).status,
    CommandStatus.Applied)
  company.step(TICK_HZ)
  const [active] = readFaults(company)
  assert.deepEqual([active.charger, active.fault, active.restarting], [charger, FaultType.FirmwareFault, false])
  assert.throws(() => restartCharger(company, charger, 'hard'), TypeError)
  // The player's restart picks a hard one for firmware. It can fail, so retry.
  for (let attempt = 1; readFaults(company).length; attempt++) {
    assert.ok(attempt <= 5, 'restarts did not clear the fault')
    assert.notEqual(restartCharger(company, charger).status, CommandStatus.Rejected)
    company.step(TICK_HZ)
    assert.equal(readFaults(company)[0]?.restarting, true)
    for (let second = 0; second < 600 && readFaults(company)[0]?.restarting; second++) company.step(TICK_HZ)
  }
  // A power cycle in a chosen mode also works on a healthy charger.
  assert.notEqual(restartCharger(company, charger, ResetMode.Soft).status, CommandStatus.Rejected)
  company.free()
})
