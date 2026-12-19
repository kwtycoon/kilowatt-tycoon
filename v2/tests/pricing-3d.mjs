// Compare the controller and observer against a separately integrated bill.
// This site buys AC and sells DC. kWh at the cabinet exclude conversion loss.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, mesa, shown, state } from './game-page.mjs'
import {
  bindingsLoader, gameTabs, inspectCabinet, observe, reply, request, send, take, withEvents,
} from './company-page.mjs'

const near = (actual, expected, tolerance) =>
  assert.ok(Math.abs(actual - expected) < tolerance, actual + ' vs ' + expected)

test('both inspectors agree with the power limits, time of use boundary and ledger', {
  timeout: mesa ? 1_500_000 : 480_000,
}, async t => {
  const { GameCompany, OcpiCpo } = await bindingsLoader(t)()
  const sites = [1, 2].map(site => ({
    site, layout: 'Express', seed: 42, supervised: true, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }))
  const network = 'price'
  const host = GameCompany.live(network, Date.parse('2027-05-03T08:59:00Z'), JSON.stringify(sites))
  t.after(() => host.free())
  host.configure_scenario(JSON.stringify({
    arrivals: [{
      location: 1, tick: 2, visit: 'tour', energy_kwh: 20,
      patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
    }],
  }))
  const execute = cmd => JSON.parse(host.execute(JSON.stringify(cmd)))
  assert.equal(execute({
    network_id: network, site: 1, installation: 0, action: { kind: 'upgrade', id: 'DynamicPricing' },
  }).status, 'applied')
  // The installed release host also observes these exact visits from OCPI.
  // The small no-modules development guest only exposes the company.
  if (process.env.KWT_HOST_ARCHIVE) assert.ok(OcpiCpo)
  const cpo = OcpiCpo && new OcpiCpo(host, '{}')
  if (cpo) t.after(() => cpo.free())
  function advance(ticks) {
    let next
    for (; ticks > 0; ticks -= 30) {
      next = JSON.parse(host.advance(Math.min(30, ticks)))
      cpo?.sync(host)
    }
    return next
  }
  let frame = advance(690)
  const station = () => frame.sites[0]
  const outlet = () => station().outlets[1]
  assert.equal(outlet().contact.visit, 'tour')
  const charger = outlet().charger_id
  const untouched = frame.sites[1]
  const opening = frame.cash_cents
  const { a, b, tabs, errors } = await gameTabs(t, frame)

  function impose(operation) {
    const result = JSON.parse(host.operate(JSON.stringify({ type: 'operate', network_id: network, operation })))
    assert.equal(result.status, 'applied', result.reason)
  }
  const external = kw => impose({ kind: 'constraint', charger, source: 'test-host', kw })
  const grid = kw => impose({ kind: 'import', location: 1, kw })
  async function apply(name, action, status = 'applied') {
    const { id, intent: { command } } = await request(a, name, 1)
    assert.equal(command.site, 1)
    assert.equal(command.network_id, network)
    assert.deepEqual(command.action, action)
    if (action.kind === 'operate') assert.deepEqual(command.charger_id, charger)
    const result = execute(command)
    assert.equal(result.status, status, result.reason)
    await reply(a, id, result)
  }
  const operate = (name, input, status) => apply(name, {
    kind: 'operate', input: { outlet: 1, ...input },
  }, status)

  // Calculate using the published test site's wall clock (30 Hz), the
  // observed hardware efficiency and fixed prices. Do not sum host bills.
  let expectedWh = 0
  let expectedDollars = 0
  async function interval(end, kw, rate, mode, across = false) {
    const duration = end - frame.tick
    const start = outlet().wh
    const wh = kw * duration / 108
    frame = withEvents(host, frame, advance(duration))
    expectedWh += wh
    // Exactly half of the 08:59:59.5 to 09:00:00.5 sample is off-peak.
    expectedDollars += wh / 1000 * (across ? (0.30 + 0.55) / 2 : rate)
    assert.equal(outlet().kw, kw)
    near(outlet().wh - start, wh, 0.001)
    near(outlet().wh, expectedWh, 0.001)
    assert.deepEqual(frame.sites[1].tariff, untouched.tariff)
    assert.deepEqual(frame.sites[1].outlets, untouched.outlets)
    const label = mode + '  ·  $' + rate.toFixed(2) + '/kWh'
    for (const p of tabs) {
      await send(p, frame)
      await observe(p, frame)
      await p.waitForFunction(({ label, meter }) => {
        const panel = window.__kwtycoon_bridge?.inspector
        return panel?.Rate === label && panel?.Meter?.includes(meter)
      }, { label, meter: 'Meter ' + outlet().wh.toFixed(1) + ' Wh' })
      near((await state(p)).cash, frame.cash_cents / 100, 0.04)
    }
  }
  async function cycle() {
    await button(a, 'Close inspector')
    await button(a, 'Manage station')
    await button(a, 'Pricing')
    await apply('Increase PricingMode', { kind: 'strategy', control: 'PricingMode', decrease: false })
    await button(a, 'Close station panel')
    await inspectCabinet(a, outlet().pad)
  }

  for (const p of tabs) await inspectCabinet(p, outlet().pad)
  await shown(b, 'Admit visit', false)
  await shown(b, 'Limit to 60 kW', false)
  await operate('Admit visit', {
    kind: 'admission', visit: 'tour', attempt: outlet().attempt, allow: true,
  }, 'pending')
  await operate('Limit to 60 kW', { kind: 'limit', kw: 60, until: null })
  external(40)
  await interval(810, 40, 0.45, 'Flat')
  // The existing handoff test clears the operator first. Reverse the order
  // here and hold the 60 kW operator setting through the site import test.
  external(null)
  await interval(930, 60, 0.45, 'Flat')
  assert.equal(outlet().constraints.operator.kw, 60)
  grid(50)
  await interval(1050, 46, 0.45, 'Flat')
  assert.equal(station().grid.current_kw, 50)
  assert.equal(station().import_limit_kw, 50)
  grid(null)
  await operate('Clear cap', { kind: 'limit', kw: null, until: null })
  await interval(1170, 138, 0.45, 'Flat')
  assert.equal(station().grid.current_kw, 150)
  await cycle()
  await interval(1785, 138, 0.30, 'TOU-Linked')
  assert.equal(station().local_seconds, 32399.5)
  await interval(1815, 138, 0.55, 'TOU-Linked', true)
  assert.equal(station().local_seconds, 32400.5)
  await interval(2115, 138, 0.55, 'TOU-Linked')
  await cycle()
  await interval(3015, 138, 0.84, 'Cost-Plus')
  await cycle()
  await interval(3915, 138, 0.35, 'Surge')
  assert.equal(station().property.utilization, 0.5)
  await cycle()
  await interval(4515, 138, 0.45, 'Flat')
  assert.equal(frame.cash_cents, opening)
  await operate('Stop charging', { kind: 'stop', attempt: outlet().attempt }, 'pending')
  await interval(4545, 0, 0.45, 'Flat')

  const bills = frame.transitions.events.filter(e => e.event.charging_stopped)
  assert.equal(bills.length, 1)
  const receipt = bills[0].event.charging_stopped
  assert.deepEqual(receipt.reading.session.charger, charger)
  near(receipt.reading.energy_wh, expectedWh, 0.001)
  near(receipt.revenue, expectedDollars, 0.00001)
  near(station().property.revenue, expectedDollars, 0.00001)
  const cents = Math.round(expectedDollars * 100)
  assert.equal(cents, 232)
  assert.equal(frame.cash_cents, opening + cents)
  assert.equal(frame.company.game.ledger.cache_gross_revenue, '2.32')
  const audit = JSON.parse(host.business_report()).locations[0].chargers[1]
  near(audit.energy_wh, expectedWh, 0.001)
  assert.equal(audit.charging_revenue_cents, cents)
  if (cpo) {
    const read = path => JSON.parse(cpo.handle_request(JSON.stringify({ method: 'GET', path }))).body.data
    const charges = read('cdrs')
    assert.equal(charges.length, 1)
    const [bill] = charges
    near(bill.total_energy * 1000, expectedWh, 0.001)
    assert.deepEqual(bill.total_cost, { before_taxes: cents / 100 })
    const record = read('sessions/' + bill.session_id)
    assert.deepEqual(bill.charging_periods, record.charging_periods)
    const prices = new Map(bill.tariffs.map(t => [t.id, t.elements[0].price_components[0].price]))
    assert.deepEqual(bill.charging_periods.map(p => prices.get(p.tariff_id)), [0.45, 0.30, 0.55, 0.84, 0.35, 0.45])
    const dollars = bill.charging_periods.reduce((sum, p) =>
      sum + p.dimensions.find(d => d.type === 'ENERGY').volume * prices.get(p.tariff_id), 0)
    near(dollars, expectedDollars, 0.00001)
  }
  assert.equal(outlet().receipts, 1)
  for (const p of tabs) {
    assert.equal((await state(p)).inspector.Revenue, '$2.32')
    assert.equal(await take(p), null)
  }
  assert.deepEqual(errors, [])
})
