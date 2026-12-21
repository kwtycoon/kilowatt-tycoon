// Trusted host dispatch of a driver or the technician, through the public SDK.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  ArrivalRefusal, CommandStatus, ConnectorStandard, configureScenario, createCompany, dispatchDriver,
  dispatchTechnician, FaultType, GameCompany, Layout, PatienceLevel, readEquipment, readReport, TICK_HZ, TrafficProfile,
  VehicleType,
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
  assert.throws(() => dispatchTechnician(company, { charger, incident, window: [0, 1] }), TypeError)
  assert.equal(dispatchTechnician(company, { charger, incident }).status, CommandStatus.Pending)
  assert.equal(dispatchTechnician(company, { charger, incident }).status, CommandStatus.Rejected)
  for (let second = 0; second < 120; second++) company.step(TICK_HZ)
  assert.equal(snapshot(company).sites[0].incidents[0], null)
  assert.equal(readReport(company).technician.travel_ticks, 3 * TICK_HZ)
  company.free()
})
