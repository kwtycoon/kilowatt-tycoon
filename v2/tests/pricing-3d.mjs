// Compare the controller and observer against a separately integrated bill.
// This site buys AC and sells DC. kWh at the cabinet exclude conversion loss.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, click, mesa, shown, state } from './game-page.mjs'
import {
  bindingsLoader, gameTabs, grant, inspectCabinet, observe, reply, request, send, take, withEvents,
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

test('solar follows the engine forecast in both tabs after restore', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const fresh = bindingsLoader(t)
  const { GameCompany } = await fresh()
  const sites = [1, 2].map(site => ({
    site, layout: 'FirstStreet', seed: 42, utc_offset_seconds: site === 1 ? 0 : -28800,
    arrivals_until: 0, random_faults: false,
  }))
  let host = GameCompany.live('sky', Date.parse('2027-05-02T15:59:56Z'), JSON.stringify(sites))
  t.after(() => host.free())
  const step = () => JSON.parse(host.advance(30))
  step()
  function apply(installation, action) {
    const outcome = JSON.parse(host.execute(JSON.stringify({ network_id: 'sky', site: 1, installation, action })))
    assert.equal(outcome.status, 'applied', outcome.reason)
  }
  const kit = { finish: 0, swivel: false }
  apply(0, { kind: 'build', tool: 'SolarCanopy', tile: [0, 0], kit })
  apply(1, { kind: 'build', tool: 'BatteryStorage', tile: [0, 2], kit })
  apply(2, { kind: 'upgrade', id: 'AdvancedPowerManagement' })
  const policy = { kind: 'strategy', control: 'SolarExportPolicy', decrease: false }
  apply(2, policy)
  let frame = step()
  const { a, b, tabs, errors } = await gameTabs(t, frame)
  const site = () => frame.sites[0]
  async function verify(page, index = 0) {
    await observe(page, frame, index)
    const expected = frame.sites[index]
    const game = await state(page)
    assert.deepEqual(game.weather, expected.weather)
    near(game.solar_kw, expected.property.solar.current_generation_kw, 1e-5)
    near(game.battery_kwh, expected.property.battery.soc_kwh, 1e-5)
    near(game.export_kw, expected.grid.export_kw, 1e-5)
    assert.equal(await take(page), null)
  }
  async function checkWeatherControl(page, solarPct) {
    await page.bringToFront()
    await shown(page, 'Weather and units')
    const game = await state(page)
    const box = game.elements['Button_Weather and units']
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await page.waitForFunction(pct =>
      window.__kwtycoon_bridge.weather_details?.includes('Solar ' + pct + '% of clear sky'), solarPct)
    const { weather_details: details } = await state(page)
    assert.ok(details.startsWith(game.weather.current_weather))
    assert.ok(details.includes(game.weather.forecast.join(' then ')))
    assert.equal(await take(page), null)
  }
  async function publish() {
    frame = withEvents(host, frame, step())
    for (const page of tabs) {
      await send(page, frame)
      await verify(page)
    }
  }
  const charge = site().property.battery.soc_kwh
  assert.ok(charge > 0)
  assert.equal(site().grid.export_kw, 0)
  for (const page of tabs) await verify(page)
  apply(2, policy)
  await publish()
  assert.equal(site().weather.current_weather, 'Sunny')
  assert.equal(site().weather.forecast[0], 'Overcast')
  near(site().grid.export_kw, 6.25, 0.01)
  await checkWeatherControl(a, 100)
  const earnings = site().property.meter.total_export_revenue
  const restored = (await fresh()).GameCompany.restore(host.checkpoint())
  host.free()
  host = restored
  await publish()
  // At 16:00 a 25 kW array has a quarter of its noon sun. Cloud cover
  // reduces that to 60%, including the power the utility actually buys.
  assert.equal(site().local_seconds, 16 * 3600)
  assert.equal(site().weather.current_weather, 'Overcast')
  near(site().grid.export_kw, 25 * 0.25 * 0.6, 1e-4)
  assert.ok(site().property.meter.total_export_revenue > earnings)
  assert.equal(site().property.battery.soc_kwh, charge)
  assert.equal(frame.sites[1].weather.current_weather, 'Sunny')
  for (const page of tabs) await checkWeatherControl(page, 60)
  await button(b, 'Choose station')
  await click(b, 'VisitSite_2')
  await verify(b, 1)
  await checkWeatherControl(b, 100)
  await verify(a)
  assert.deepEqual(errors, [])
})

test('grid import preserves the utility ceiling when the operator changes after restore', {
  timeout: mesa ? 750_000 : 240_000,
}, async t => {
  const fresh = bindingsLoader(t)
  const { GameCompany } = await fresh()
  const network_id = 'grid'
  let host = GameCompany.live(network_id, Date.parse('2027-05-02T08:00:00Z'), JSON.stringify([{
    site: 1, layout: 'Express', seed: 42, utc_offset_seconds: 0, arrivals_until: 0, random_faults: false,
  }]))
  t.after(() => host.free())
  host.configure_scenario(JSON.stringify({ arrivals: [{
    location: 1, tick: 2, visit: 'tour', energy_kwh: 20, patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
  }] }))
  const step = () => JSON.parse(host.advance(30))
  for (let i = 0; i < 30; i++) step()
  const imposed = JSON.parse(host.operate(JSON.stringify({
    type: 'operate', network_id, operation: { kind: 'import', location: 1, kw: 45, until: 990 },
  })))
  assert.equal(imposed.status, 'applied', imposed.reason)
  let frame = step()
  const { a, b, tabs, errors } = await gameTabs(t, frame)
  for (const page of tabs) {
    await button(page, 'Manage station')
    await button(page, 'Power controls')
  }

  async function readings(kw, utility, operator) {
    const site = frame.sites[0]
    near(site.grid.current_kw, kw, 1e-4)
    near(site.outlets[1].kw, kw * 0.92, 1e-4)
    const lines = ['Grid import   ' + kw.toFixed(1) + ' kW', 'Utility   ' + utility, 'Operator   ' + operator]
    for (const page of tabs) {
      await observe(page, frame)
      await page.waitForFunction(expected => {
        const text = window.__kwtycoon_bridge.grid_limits
        return text && expected.every(part => text.includes(part))
      }, lines)
      assert.equal(await take(page), null)
    }
  }
  async function apply(page, revision, kw) {
    const label = kw == null ? 'Clear' : kw + ' kW'
    const { id, intent: { command } } = await request(page, 'Grid import ' + label, revision)
    assert.deepEqual(command, {
      network_id, site: 1, installation: 0,
      action: { kind: 'operate', input: { kind: 'import', kw, until: kw == null ? null : frame.tick + 27000 } },
    })
    const result = JSON.parse(host.execute(JSON.stringify(command)))
    assert.equal(result.status, 'applied', result.reason)
    await reply(page, id, result)
  }
  async function publish() {
    frame = withEvents(host, frame, step())
    for (const page of tabs) await send(page, frame)
  }

  await readings(45, '45 kW   0:02 left', 'None')
  await shown(b, 'Grid import 50 kW', false)
  await shown(a, 'Grid import Clear', false)
  await apply(a, 1, 50)
  assert.match((await state(a)).grid_limits, /Operator   None/)
  const resumed = (await fresh()).GameCompany.restore(host.checkpoint())
  host.free()
  host = resumed
  await publish()
  await readings(45, '45 kW   0:01 left', '50 kW   14:59 left')
  await grant(a, 2, 'B', false)
  await grant(b, 2, 'B', true)
  await shown(a, 'Grid import Clear', false)
  await apply(b, 2, null)
  await publish()
  await readings(45, '45 kW   0:00 left', 'None')
  await publish()
  await readings(150, 'None', 'None')
  await apply(b, 2, 25)
  await publish()
  await readings(25, 'None', '25 kW   14:59 left')
  for (const open of [true, false]) {
    const label = open ? 'Open main breaker' : 'Close main breaker'
    await shown(a, label, false)
    const { id, intent: { command } } = await request(b, label, 2)
    assert.deepEqual(command, { network_id, site: 1, installation: 0,
      action: { kind: 'operate', input: { kind: 'main_breaker', open } },
    })
    const result = JSON.parse(host.execute(JSON.stringify(command)))
    assert.equal(result.status, 'applied', result.reason)
    await reply(b, id, result)
    await publish()
    const site = frame.sites[0]
    assert.equal(site.main_breaker_open, open)
    assert.ok(site.outlets.every(o => o.isolated === open && !o.breaker_open))
    assert.equal(site.import_limits.operator.kw, 25)
    for (const page of tabs) {
      await page.waitForFunction(label => window.__kwtycoon_bridge?.grid_limits?.includes(label),
        'Main breaker   ' + (open ? 'Open' : 'Closed'))
    }
  }
  assert.deepEqual(errors, [])
})
