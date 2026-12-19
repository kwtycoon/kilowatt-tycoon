// Run with Node in the installed host package. Only the host chooses when
// to dispatch repairs and which authorization requests to grant.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import {
  CommandStatus, configureScenario, ConnectorStandard, createCompany, FaultType,
  GameCompany, Layout, operate, OperationKind, PatienceLevel, readReport,
  TICK_HZ as hz, VehicleType,
} from './runtime.mjs'

const network = 'two-stops'
const epoch = '2027-12-31T23:59:20Z'
const fork = 5 * hz
const end = 240 * hz
const sites = [1, 2].map(site => ({
  site, layout: Layout.Express, seed: 2 + site, supervised: site === 1,
  random_faults: false, utc_offset_seconds: 0,
}))

function arrival(location, tick, visit, energy_kwh, patience) {
  return { location, tick, visit, energy_kwh, patience, vehicle: VehicleType.Sedan, inlet: ConnectorStandard.Ccs1 }
}

const scenario = {
  arrivals: [
    arrival(1, 2, 'early', 1.5, PatienceLevel.High),
    arrival(2, 3, 'waiting', 1, PatienceLevel.VeryLow),
    arrival(2, 120 * hz, 'later', 1.5, PatienceLevel.Low),
  ],
  faults: [
    { tick: 1, charger: { location: 2, serial: 1 }, fault: FaultType.CableDamage },
    { tick: 30 * hz, charger: { location: 1, serial: 1 }, fault: FaultType.GroundFault },
  ],
  technician: {
    available_from: 15 * hz, available_until: end,
    travel_ticks: 5 * hz, repair_ticks: 10 * hz,
  },
}

const company = createCompany({ networkId: network, epoch, sites })
configureScenario(company, scenario)

for (let tick = 0; tick < fork; tick += hz) company.step(hz)
const checkpoint = company.checkpoint()

function run(host, dispatchTick) {
  const events = []
  const decisions = []
  let cursor = 0
  function record() {
    const batch = JSON.parse(host.events_since(BigInt(cursor)))
    assert.equal(batch.after, cursor)
    for (const event of batch.events) {
      assert.equal(event.sequence, ++cursor)
      events.push(event)
    }
    assert.equal(batch.through, cursor)
  }
  for (let tick = fork; tick < end; tick += hz) {
    const frame = JSON.parse(host.advance(0))
    assert.equal(frame.tick, tick)
    for (const site of frame.sites) {
      for (const [i, { charger_id, contact, awaiting_admission }] of site.outlets.entries()) {
        const charger = JSON.stringify(charger_id)
        const incident = site.incidents[i]
        // The incident ID can be zero. Take the first site at 60 seconds
        // and vary only the second site's dispatch time across policies.
        if (incident != null && tick === (site.id === 1 ? 60 * hz : dispatchTick)) {
          const outcome = JSON.parse(host.dispatch_repair(charger, BigInt(incident), 1))
          assert.equal(outcome.status, CommandStatus.Pending, outcome.reason)
          decisions.push({ tick, kind: 'dispatch', charger: charger_id, incident })
        }
        // Hold approval at the first cabinet until it fails. The driver
        // unplugs and tries a second cabinet with a new physical attempt.
        if (awaiting_admission && site.id === 1 && charger_id.serial === 2) {
          const { attempt, visit } = contact
          const operation = { kind: OperationKind.Authorize, attempt, visit, allow: true }
          const outcome = operate(host, operation)
          assert.equal(outcome.status, CommandStatus.Pending, outcome.reason)
          decisions.push({ tick, ...operation })
        }
      }
    }
    host.step(hz)
    record()
  }
  const report = readReport(host)
  assert.equal(report.network_id, network)
  assert.equal(report.tick, end)
  assert.equal(report.locations[0].retried, 1)
  assert.equal(report.locations[1].abandoned, 1)
  const units = report.locations.flatMap(site => site.chargers)
  const total = key => units.reduce((sum, unit) => sum + unit[key], 0)
  assert.equal(total('failed_attempts'), 2)
  assert.equal(total('successful_attempts'), 2)
  assert.ok(total('charging_revenue_cents') > 0 && total('energy_wh') >= 3000)
  assert.equal(report.technician.travel_ticks, 2 * scenario.technician.travel_ticks)
  assert.ok(report.repair_cost_cents > 0 && report.technician.on_site_ticks > 0)
  assert.equal(report.repair_cost_cents, total('repair_cost_cents'))
  assert.ok(Number.isSafeInteger(report.operating_profit_cents))
  for (const unit of units) assert.ok(unit.availability != null && unit.availability >= 0 && unit.availability <= 1)
  for (const site of report.locations) assert.equal(site.arrivals, site.served + site.abandoned)
  host.free()
  return { events, decisions, report }
}

const early = run(company, fork)
const replay = run(GameCompany.restore(checkpoint), fork)
assert.deepEqual(replay, early)
const late = run(GameCompany.restore(checkpoint), 110 * hz)
const downtime = result => result.report.locations[1].chargers[0].downtime_ticks
assert.ok(downtime(late) > downtime(early))

function summarize({ events, decisions, report }) {
  const sha256 = createHash('sha256').update(JSON.stringify(events)).digest('hex')
  return { event_count: events.length, events_sha256: sha256, decisions, report }
}

console.log(JSON.stringify({
  network, epoch, sites, scenario, tick_hz: hz, fork_tick: fork, end_tick: end,
  units: { energy: 'Wh', money: 'USD cents', time: 'ticks', availability: 'fraction' },
  replay_matched: true, early: summarize(early), late: summarize(late),
}))
