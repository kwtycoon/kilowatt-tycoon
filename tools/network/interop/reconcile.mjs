import assert from 'node:assert/strict'
import { TICK_HZ } from '@kwt/host/contract'

const near = (actual, expected, tolerance = 0.001) =>
  assert.ok(Math.abs(actual - expected) <= tolerance, actual + ' vs ' + expected)
const byId = rows => [...rows].sort((a, b) => a.id.localeCompare(b.id))

export function inventory(locations) {
  assert.equal(locations.length, 2)
  const evses = locations.flatMap(l => l.evses)
  assert.deepEqual(evses.map(e => [e.uid, ...e.connectors.map(c => c.id)]), [
    ['E01-1-1', '1', '2'], ['E01-1-2', '1', '2'],
    ['E01-2-1', '1'], ['E01-2-2', '1'], ['E01-2-3', '1'],
  ])
  return evses.map(e => e.status)
}

export function power(frame, expected, disabled = false) {
  const [dc, ac] = frame.sites
  assert.equal(dc.grid.current_kva <= 180.001 && ac.grid.current_kva <= 60.001, true)
  assert.equal(ac.outlets[2].disabled, disabled)
  const actual = [...dc.outlets, ...ac.outlets].map(o => o.kw)
  for (const [i, kw] of [...expected, 0].entries()) near(actual[i], kw)
  return actual.map(kw => Number(kw.toFixed(2)))
}

// Compare the calls that actually got an answer on the WebSocket with
// register readings from the company journal. Transaction IDs are local
// to the station. Several peers intentionally return the same number.
function transaction(link, attempt, opening, reading, samples, remote, epoch) {
  const { modern, frames, transaction } = link
  const byAction = name => frames.filter(f => f.action === name)
  const auth = byAction('Authorize')
  assert.equal(auth.length, 1)
  assert.equal((auth[0].reply.idTagInfo ?? auth[0].reply.idTokenInfo).status, 'Accepted')
  const messages = byAction(modern ? 'TransactionEvent' : 'MeterValues')
  const starts = modern ? messages.filter(f => f.body.eventType === 'Started') : byAction('StartTransaction')
  const ends = modern ? messages.filter(f => f.body.eventType === 'Ended') : byAction('StopTransaction')
  assert.equal(starts.length, 1)
  assert.equal(ends.length, 1)
  const start = starts[0].body
  const end = ends[0].body
  assert.equal(start.evse?.connectorId ?? start.connectorId, attempt.connector.number)
  if (modern) {
    assert.equal(start.evse.id, attempt.connector.evse.number)
    assert.equal(end.triggerReason === 'RemoteStop', remote)
    assert.deepEqual(messages.map(m => m.body.seqNo), messages.map((_, i) => i))
  } else {
    assert.equal(end.reason === 'Remote', remote)
    assert.equal(end.transactionId, transaction)
    near(start.meterStart, opening, 0.5)
    near(end.meterStop, reading.meter_wh, 0.5)
  }
  let registers = 0
  for (const { body } of messages) {
    assert.equal(body.transactionInfo?.transactionId ?? body.transactionId, transaction)
    for (const { timestamp, sampledValue } of body.meterValue ?? []) {
      const register = sampledValue.find(s => s.measurand === 'Energy.Active.Import.Register')
      assert.equal(register.unitOfMeasure?.unit ?? register.unit, 'Wh')
      const tick = Math.round((Date.parse(timestamp) - Date.parse(epoch)) * TICK_HZ / 1000)
      // Readings continue while a session has no power. The register then
      // still shows the last meter change.
      const last = [...samples].findLast(([at]) => at <= tick)?.[1] ?? opening
      const expected = register.context === 'Transaction.Begin' ? opening
        : register.context === 'Transaction.End' ? reading.meter_wh : last
      near(Number(register.value), expected, 0.00051)
      registers++
    }
  }
  assert.ok(registers > 60)
  return { transaction, registers, lastSequence: end.seqNo }
}

export async function reconcile({ group, roaming, links, events, frame, epoch }) {
  const journal = name => events.flatMap(e => e.event[name] ? [e.event[name]] : [])
  const starts = journal('charging_started')
  const stops = journal('charging_stopped')
  const decisions = journal('authorization_decided')
  assert.equal(starts.length, 4)
  assert.equal(stops.length, 4)
  assert.deepEqual(decisions.map(d => d.allow), [true, true, true, true, false])
  const denied = decisions.at(-1).attempt
  assert.deepEqual(denied.connector.evse.charger, { location: 1, serial: 1 })
  assert.equal(denied.number, 2)
  const refused = journal('vehicle_connected').find(e => e.attempt.number === 2)
  assert.equal(refused.visit, 'visit-00002')
  assert.deepEqual(refused.attempt, denied)
  const sessionRows = await roaming.call('sessions')
  const bills = await roaming.call('cdrs')
  const stored = await roaming.call('stored')
  assert.equal(sessionRows.length, 4)
  assert.equal(bills.length, 4)
  assert.deepEqual(byId(stored.sessions), byId(sessionRows))
  assert.deepEqual(byId(stored.cdrs), byId(bills))
  assert.deepEqual(byId(stored.tariffs), byId(await roaming.call('tariffs')))
  assert.deepEqual(inventory(byId(stored.locations)), inventory(await roaming.call('locations')))
  assert.deepEqual(stored.results.map(r => [r.id, r.body.result]),
    ['set', 'read', 'clear', 'stop'].map(id => [id, 'ACCEPTED']))
  const schedule = stored.results[1].body.profile.charging_profile
  assert.equal(schedule.charging_rate_unit, 'W')
  assert.deepEqual(schedule.charging_profile_period, [{ start_period: 0, limit: 3500 }])
  const controlled = sessionRows.find(s => s.evse_uid === 'E01-2-1')
  assert.deepEqual(stored.updates.map(({ id, body }) => [
    id, body.charging_profile.charging_rate_unit, body.charging_profile.charging_profile_period[0].limit,
  ]), [[controlled.id, 'W', 3500], [controlled.id, 'W', 11500]])
  const ac = links[2]
  const notices = ac.frames.filter(m => ['NotifyChargingLimit', 'ClearedChargingLimit'].includes(m.action))
  if (ac.modern) {
    assert.deepEqual(notices.map(m => m.action), ['NotifyChargingLimit', 'ClearedChargingLimit'])
    const [set, clear] = notices
    assert.equal(set.body.chargingLimit.chargingLimitSource, 'Other')
    assert.equal(set.body.chargingSchedule[0].chargingSchedulePeriod[0].limit, 3500)
    assert.equal(set.error, undefined)
    assert.equal(clear.error, 'NotImplemented')
    assert.ok(ac.frames.slice(ac.frames.indexOf(clear) + 1).some(m => m.action === 'TransactionEvent' &&
      m.body.eventType === 'Ended' && m.reply))
  } else assert.deepEqual(notices, [])
  const { descriptions, entries } = frame.company.game.ledger.journal
  const income = entries.filter(([, i]) => descriptions[i][2] === 'Income:Charging')
    .map(([, i, amount]) => [descriptions[i][0], Math.round(Number(amount) * 100)])
  const cents = [137, 225, 22, 13]
  assert.deepEqual(income, [
    ['Charging session', 137], ['Charging session', 13], ['Charging session', 22],
    ['Post-charge idle fee', 2], ['Charging session', 225], ['Post-charge idle fee', 2],
  ])
  const report = JSON.parse(group.company.business_report())
  for (const site of frame.sites) {
    const { settled, vehicle, imported, cabinet_loss } = site.energy
    near(settled, site.outlets.reduce((sum, o) => sum + o.wh / 1000, 0), 0.00001)
    near(vehicle, settled, 0.00001)
    near(imported, vehicle + cabinet_loss, 0.00001)
  }

  const rows = []
  for (const [i, link] of links.entries()) {
    const boots = link.frames.filter(m => m.action === 'BootNotification')
    assert.equal(boots.length, 1)
    assert.equal(boots[0].reply.status, 'Accepted')
    assert.ok(link.frames.some(m => m.action === 'Heartbeat' && m.reply.currentTime))
    const { location, serial } = link.charger
    const same = c => c.location === location && c.serial === Number(serial)
    const outlet = frame.sites[location - 1].outlets[Number(serial) - 1]
    if (i === 4) {
      assert.equal(outlet.receipts, 0)
      assert.ok(!link.frames.some(m => ['Authorize','TransactionEvent','StartTransaction'].includes(m.action)))
      continue
    }
    const { session, attempt, opening_wh } = starts.find(s => same(s.session.charger))
    const { reading, remote } = stops.find(s => same(s.reading.session.charger))
    assert.equal(outlet.receipts, 1)
    assert.deepEqual(reading.session, session)
    assert.deepEqual(reading.attempt, attempt)
    assert.deepEqual(decisions.find(d => same(d.attempt.connector.evse.charger)).attempt, attempt)
    assert.equal(Boolean(remote), i === 0 || i === 3)
    near(reading.meter_wh, outlet.wh)
    near(reading.energy_wh, reading.meter_wh - opening_wh)
    const samples = new Map()
    for (const { tick, event } of events) {
      const sample = event.meter_updated
      if (sample && same(sample.session.charger)) {
        assert.deepEqual(sample.session, session)
        samples.set(tick, sample.meter_wh)
      }
    }
    const matched = transaction(link, attempt, opening_wh, reading, samples, !!remote, epoch)
    const uid = 'E01-' + location + '-' + serial
    const record = sessionRows.find(s => s.evse_uid === uid)
    const bill = bills.find(c => c.session_id === record.id)
    assert.equal(record.status, 'COMPLETED')
    assert.equal(record.connector_id, String(attempt.connector.number))
    assert.equal(record.location_id, 'E01-LOC-site-' + location)
    assert.equal(bill.cdr_location.id, record.location_id)
    assert.equal(bill.cdr_location.evse_uid, uid)
    assert.equal(bill.cdr_location.connector_id, record.connector_id)
    assert.deepEqual(JSON.parse(group.cpo.meter(record.id)), reading)
    near(bill.total_energy * 1000, reading.energy_wh)
    near(record.kwh * 1000, reading.energy_wh)
    assert.deepEqual(record.total_cost, { before_taxes: cents[i] / 100 })
    assert.deepEqual(record.total_cost, bill.total_cost)
    assert.deepEqual(bill.charging_periods, record.charging_periods.map(period => {
      assert.deepEqual(period.dimensions.map(d => d.type), ['ENERGY', 'POWER', 'STATE_OF_CHARGE'])
      return { ...period, dimensions: [period.dimensions[0]] }
    }))
    const audit = report.locations[location - 1].chargers.find(a => same(a.charger))
    assert.equal(audit.charging_revenue_cents, cents[i])
    near(audit.energy_wh, reading.energy_wh)
    rows.push({ uid, connector: attempt.connector.number, attempt: attempt.number, session: session.serial,
      ...matched, wh: Number(reading.energy_wh.toFixed(3)), cents: cents[i] })
  }
  return {
    rows, callbacks: stored.results.length, denied: decisions.filter(d => !d.allow).length,
    profile_updates_w: stored.updates.map(({ body }) => body.charging_profile.charging_profile_period[0].limit),
  }
}
