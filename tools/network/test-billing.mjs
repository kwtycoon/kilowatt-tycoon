// Reconcile physical Wh, both wire formats and the company's posted cents
// using a fresh offline install. These peers are deterministic local fixtures.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { OcpiCpo } from '@kwt/host/node'
import { Visit, callback, ends, longVisit, starts, versions } from './protocol-fixture.mjs'

const near = (actual, expected, tolerance = 0.001) =>
  assert.ok(Math.abs(actual - expected) <= tolerance, actual + ' vs ' + expected)

function postings(r) {
  const { descriptions, entries } = r.frame.company.game.ledger.journal
  return entries.filter(([, i]) => descriptions[i][2] === 'Income:Charging')
    .map(([, i, amount]) => [descriptions[i][0], Math.round(Number(amount) * 100)])
}

function reconcile(r, expectedWh, cents, interrupted) {
  const { events } = JSON.parse(r.company.events_since(0n))
  const openings = events.filter(e => e.event.charging_started)
  const closings = events.filter(e => e.event.charging_stopped)
  assert.equal(openings.length, 1)
  assert.equal(closings.length, 1)
  const { session, attempt, opening_wh: opening } = openings[0].event.charging_started
  const { reading, revenue, interrupted: stopped } = closings[0].event.charging_stopped
  assert.equal(stopped, interrupted)
  assert.deepEqual(reading.session, session)
  assert.deepEqual(reading.attempt, attempt)
  assert.equal(reading.meter_wh, r.outlet.wh)
  near(reading.meter_wh - opening, expectedWh)
  near(reading.energy_wh, expectedWh)
  const samples = new Map()
  let previous = opening
  for (const { tick, event } of events) {
    const sample = event.meter_updated
    if (!sample) continue
    assert.deepEqual(sample.session, session)
    assert.ok(sample.meter_wh >= previous)
    assert.equal(sample.rate.price_per_kwh, tick <= 1500 ? 0.30 : 0.55)
    assert.equal(sample.rate.mode, 'TouLinked')
    previous = sample.meter_wh
    samples.set(tick, previous)
  }
  assert.equal(previous, reading.meter_wh)
  const epoch = Date.parse(r.clock.epoch)
  const transactions = r.messages.filter(m => m[2] === 'TransactionEvent')
  if (r.modern) assert.deepEqual(transactions.map(m => m[3].seqNo), transactions.map((_, i) => i))
  assert.equal(r.messages.filter(starts).length, 1)
  assert.equal(r.messages.filter(ends).length, 1)
  const [start, end] = [starts, ends].map(match => r.messages.find(match)[3])
  if (!r.modern) {
    near(start.meterStart, opening, 0.5)
    near(end.meterStop, reading.meter_wh, 0.5)
    assert.equal(end.transactionId, r.transaction)
  }
  let count = 0
  for (const [, , action, body] of r.messages) {
    if (action !== 'TransactionEvent' && action !== 'MeterValues') continue
    assert.equal(body.transactionInfo?.transactionId ?? body.transactionId, r.transaction)
    for (const { timestamp, sampledValue } of body.meterValue ?? []) {
      const tick = Math.round((Date.parse(timestamp) - epoch) * 30 / 1000)
      const register = sampledValue.find(m => m.measurand === 'Energy.Active.Import.Register')
      assert.equal(register.unitOfMeasure?.unit ?? register.unit, 'Wh')
      // Readings continue while a session has no power. The register then
      // still shows the last meter change.
      const last = [...samples].findLast(([at]) => at <= tick)?.[1] ?? opening
      const wh = register.context === 'Transaction.Begin' ? opening
        : register.context === 'Transaction.End' ? reading.meter_wh : last
      near(Number(register.value), wh, 0.00051)
      count++
    }
  }
  assert.ok(count >= 3)
  const sessions = r.data('sessions')
  const bills = r.data('cdrs')
  assert.equal(sessions.length, 1)
  assert.equal(bills.length, 1)
  const [record] = sessions
  const [bill] = bills
  assert.equal(record.status, 'COMPLETED')
  assert.equal(record.id, bill.session_id)
  assert.deepEqual(bill.charging_periods, record.charging_periods.map(period => {
    assert.deepEqual(period.dimensions.map(d => d.type), ['ENERGY', 'POWER', 'STATE_OF_CHARGE'])
    return { ...period, dimensions: [period.dimensions[0]] }
  }))
  assert.equal(record.kwh, bill.total_energy)
  assert.equal(record.kwh, reading.energy_wh / 1000)
  assert.equal(JSON.parse(r.cpo.meter(record.id)).meter_wh, reading.meter_wh)
  assert.deepEqual(bill.total_cost, { before_taxes: cents / 100 })
  assert.deepEqual(record.total_cost, bill.total_cost)
  assert.deepEqual(bill.total_energy_cost, bill.total_cost)
  const audit = JSON.parse(r.company.business_report()).locations[0].chargers[0]
  near(audit.energy_wh, expectedWh)
  assert.equal(audit.charging_revenue_cents, cents)
  assert.equal(r.outlet.receipts, cents ? 1 : 0)
  assert.equal(cents ? Math.round(revenue * 100) : revenue, cents || null)
  assert.deepEqual(postings(r), cents ? [['Charging session', cents]] : [])
  return bill
}

function setup(t, version) {
  const config = structuredClone(longVisit)
  config.traffic_profile.custom.dc_kwh = [2, 2]
  config.traffic_profile.custom.dc_minutes = [1, 1]
  config.utc_offset_seconds = 9 * 3600 // local 09:00 coincides with UTC midnight
  const r = new Visit(t, version, config)
  for (const action of [
    { kind: 'upgrade', id: 'DynamicPricing' },
    { kind: 'strategy', control: 'PricingMode', decrease: false },
    { kind: 'strategy', control: 'IdleFee', decrease: false },
  ]) {
    const command = { network_id: 'trial', site: 1, installation: 0, action }
    assert.equal(JSON.parse(r.company.execute(JSON.stringify(command))).status, 'applied')
  }
  r.pump()
  return r
}

function limit(r, kw) {
  assert.equal(r.operate({ kind: 'limit', charger: r.outlet.charger_id, kw, until: null }).status, 'applied')
  r.pump()
}

function profile(r, clear) {
  const path = 'chargingprofiles/' + r.data('sessions')[0].id
  const input = clear
    ? { method: 'DELETE', request_id: 'drop', query: { response_url: callback } }
    : { method: 'PUT', request_id: 'cap', body: { response_url: callback, charging_profile: {
      charging_rate_unit: 'W', duration: 180, charging_profile_period: [{ start_period: 0, limit: 30000 }],
    } } }
  assert.equal(r.request(path, input).body.data.result, 'ACCEPTED')
  r.pump()
}

function pause(r, suspended) {
  const { session } = r.outlet.contact
  assert.equal(r.operate({ kind: 'set_suspended', session, suspended }).status, 'applied')
  r.pump()
}

function interval(r, ticks, kw) {
  const before = r.outlet.wh
  r.step(ticks)
  assert.equal(r.outlet.kw, kw)
  near(r.outlet.wh - before, ticks * kw / (30 * 3.6))
}

for (const version of versions) {
  for (const first of ['operator', 'roaming']) {
    test(version + ' reconciles a midnight charge and idle fee when clearing ' + first + ' first', t => {
      const r = setup(t, version)
      r.profile(40, 240)
      limit(r, 60)
      r.until(() => r.outlet.wh > 0)
      assert.equal(r.clock.tick, 631)
      assert.equal(r.outlet.kw, 40)
      near(r.outlet.wh, 40 * 18 / 108)
      profile(r, false)
      interval(r, 210, 30)
      const operatorFirst = first === 'operator'
      if (operatorFirst) limit(r, null)
      else profile(r, true)
      interval(r, 120, operatorFirst ? 30 : 40)
      assert.equal(r.call('drop', 'ClearChargingProfile', r.modern ? { chargingProfileId: 3 } : { id: 3 }).status, 'Accepted')
      interval(r, 119, operatorFirst ? 30 : 60)
      pause(r, true)
      interval(r, 90, 0)
      r.restore()
      pause(r, false)
      if (operatorFirst) profile(r, true)
      else limit(r, null)
      interval(r, 330, 120)
      assert.equal(Date.parse(r.clock.utc), Date.UTC(2028, 0, 1))
      assert.equal(r.frame.sites[0].local_seconds, 32400)
      // Integrate kW * ticks independently of the receipt and CPO.
      const offPeak = (40 * 18 + 30 * 210 + (operatorFirst ? 30 * 239 : 40 * 120 + 60 * 119)
        + 120 * 330) / 108000
      near(r.outlet.wh, offPeak * 1000)
      const cents = Math.round((offPeak * 0.30 + (2 - offPeak) * 0.55) * 100)
      assert.equal(cents, operatorFirst ? 98 : 96)
      const before = r.frame.cash_cents
      r.restore()
      r.until(() => r.outlet.receipts === 1)
      const bill = reconcile(r, 2000, cents, false)
      assert.equal(r.frame.cash_cents, before + cents)
      assert.equal(bill.charging_periods.length, 2)
      assert.equal(bill.charging_periods[1].start_date_time, '2028-01-01T00:00:00.000Z')
      const tariffs = new Map(bill.tariffs.map(t => [t.id, t.elements[0].price_components[0].price]))
      assert.deepEqual(bill.charging_periods.map(p => tariffs.get(p.tariff_id)), [0.30, 0.55])
      for (const [i, period] of bill.charging_periods.entries()) {
        assert.equal(period.dimensions[0].type, 'ENERGY')
        near(period.dimensions[0].volume, i ? 2 - offPeak : offPeak, 1e-6)
      }
      for (const corrupt of [
        cdr => { cdr.total_energy += 1 },
        cdr => { cdr.total_cost.before_taxes += 0.01 },
        cdr => { cdr.tariffs.pop() },
        cdr => { cdr.charging_periods[0].dimensions[0].volume += 0.1 },
        cdr => { cdr.charging_periods[0].dimensions.push({ type: 'POWER', volume: 10 }) },
      ]) {
        const damaged = JSON.parse(r.cpo.checkpoint(r.company))
        corrupt(damaged.cdrs[bill.id])
        assert.throws(() => OcpiCpo.restore(r.company, JSON.stringify(damaged)), /invalid saved session/)
      }
      const idle = () => r.frame.sites[0].property.cabinets[0].idle
      assert.equal(idle().end, null)
      const saved = r.group.checkpoint()
      for (let run = 0; run < 2; run++) {
        if (run) r.restore(saved)
        r.until(() => idle().end !== null)
        const { start, end, per_minute } = idle()
        assert.equal(per_minute, 0.55)
        const fee = Math.round((end - start) * 55 / 60)
        assert.equal(fee, 2)
        r.step(30)
        assert.equal(r.frame.cash_cents, before + cents + fee)
        assert.deepEqual(postings(r), [['Charging session', cents], ['Post-charge idle fee', fee]])
        assert.deepEqual(r.data('cdrs'), [bill])
        assert.equal(r.outlet.receipts, 1)
        assert.equal(r.outlet.wh, 2000)
        const sent = JSON.parse(r.cpo.take_outbound())
        assert.deepEqual(sent.filter(m => m.path === 'cdrs').map(m => m.body), [bill])
      }
    })
  }

  for (const reason of ['remote stop', 'zero-power timeout']) {
    test(version + ' bills delivered energy once after a ' + reason, t => {
      const r = setup(t, version)
      r.until(() => r.outlet.wh > 0)
      interval(r, 180, 120)
      near(r.outlet.wh, 220)
      const session = r.outlet.contact.session
      if (reason === 'remote stop') {
        assert.equal(r.operate({ kind: 'stop', session }).status, 'pending')
      } else {
        pause(r, true)
        interval(r, 1800, 0)
      }
      r.restore()
      r.until(() => !r.outlet.contact)
      // Both exits settle the same 0.220 kWh delivered at $0.30/kWh.
      const bill = reconcile(r, 220, 7, true)
      const component = bill.tariffs[0].elements[0].price_components[0]
      assert.equal(component.type, 'ENERGY')
      assert.equal(component.price, 0.30)
      assert.equal(r.operate({ kind: 'stop', session }).status, 'rejected')
      r.restore()
      r.step(10)
      assert.deepEqual(r.data('cdrs'), [bill])
      assert.deepEqual(postings(r), [['Charging session', 7]])
    })
  }

  test(version + ' keeps a zero-power timeout free when nothing was delivered', t => {
    const r = setup(t, version)
    limit(r, 0)
    r.until(() => r.outlet.contact?.session)
    r.restore()
    r.until(() => !r.outlet.contact)
    const bill = reconcile(r, 0, 0, true)
    const component = bill.tariffs[0].elements[0].price_components[0]
    assert.equal(component.type, 'FLAT')
    assert.equal(component.price, 0)
    r.restore()
    r.step(10)
    assert.deepEqual(r.data('cdrs'), [bill])
    assert.deepEqual(postings(r), [])
  })
}

test('the ledger, business report and CDR use the same half-cent rounding', t => {
  const config = structuredClone(longVisit)
  config.traffic_profile.custom.dc_kwh = [0.25, 0.25]
  config.traffic_profile.custom.dc_minutes = [1, 1]
  const r = new Visit(t, versions[1], config)
  const command = {
    network_id: 'trial', site: 1, installation: 0,
    action: { kind: 'strategy', control: 'EnergyPrice', decrease: false },
  }
  assert.equal(JSON.parse(r.company.execute(JSON.stringify(command))).status, 'applied')
  r.until(() => r.outlet.receipts === 1)
  assert.equal(r.outlet.wh, 250)
  assert.equal(r.outlet.revenue, 0.125)
  assert.deepEqual(postings(r), [['Charging session', 12]])
  const audit = JSON.parse(r.company.business_report()).locations[0].chargers[0]
  assert.equal(audit.charging_revenue_cents, 12)
  assert.deepEqual(r.data('cdrs')[0].total_cost, { before_taxes: 0.12 })
})
