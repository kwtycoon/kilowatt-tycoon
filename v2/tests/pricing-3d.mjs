// Compare the controller and observer against a separately integrated bill.
// This site buys AC and sells DC. kWh at the cabinet exclude conversion loss.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { installedCompany } from './installed-company.mjs'
import { button, click, mesa, readings as expectReadings, shown, state, tap } from './game-page.mjs'
import { observe, withEvents } from './company-page.mjs'

const near = (actual, expected, tolerance) =>
  assert.ok(Math.abs(actual - expected) < tolerance, actual + ' vs ' + expected)

test('both inspectors agree with the power limits, time of use boundary and ledger', {
  timeout: mesa ? 1_500_000 : 480_000,
}, async t => {
  const network = 'price'
  const app = await installedCompany(t, {
    networkId: network, nowMs: Date.parse('2027-05-03T08:59:00Z'),
    viewport: { width: 1600, height: 900 },
    sites: [1, 2].map(site => ({
      site, layout: 'Express', seed: 42, supervised: true, random_faults: false,
      utc_offset_seconds: 0, arrivals_until: 0,
    })),
  })
  const host = app.company
  app.sdk.configureScenario(host, {
    arrivals: [{
      location: 1, tick: 2, visit: 'tour', energy_kwh: 20,
      patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
    }],
  })
  app.step()
  app.arrange({ kind: 'upgrade', id: 'DynamicPricing' })
  const cpo = new app.sdk.OcpiCpo(host, '{}')
  t.after(() => cpo.free())
  function advance(ticks) {
    let next
    for (; ticks > 0; ticks -= 30) {
      next = app.step(Math.min(30, ticks))
      cpo.sync(host)
    }
    return next
  }
  let frame = advance(690 - app.frame.tick)
  const station = () => frame.sites[0]
  const outlet = () => station().outlets[1]
  assert.equal(outlet().contact.visit, 'tour')
  const charger = outlet().charger_id
  const untouched = frame.sites[1]
  const opening = frame.cash_cents
  const a = await app.join()
  const b = await app.join()
  const { tabs } = app

  function impose(operation) {
    const result = JSON.parse(host.operate(JSON.stringify({ type: 'operate', network_id: network, operation })))
    assert.equal(result.status, 'applied', result.reason)
  }
  const external = kw => impose({ kind: 'constraint', charger, source: 'test-host', kw })
  const grid = kw => impose({ kind: 'import', location: 1, kw })
  async function apply(name, action, status = 'applied') {
    const { command } = await app.command(a, name, status)
    assert.equal(command.site, 1)
    assert.equal(command.network_id, network)
    assert.deepEqual(command.action, action)
    if (action.kind === 'operate') assert.deepEqual(command.charger_id, charger)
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
      await observe(p, frame)
      await p.waitForFunction(({ label, meter }) => {
        const panel = window.__kwtycoon_bridge?.inspector
        return panel?.Rate === label && panel?.Meter?.includes(meter)
      }, { label, meter: 'Meter ' + outlet().wh.toFixed(1) + ' Wh' })
      near((await state(p)).cash, frame.cash_cents / 100, 0.04)
    }
  }
  async function choose(mode, step) {
    await button(a, 'Close inspector')
    await button(a, 'Manage station')
    await button(a, 'Pricing')
    await apply('Select ' + mode, { kind: 'set_strategy', control: 'PricingMode', step })
    await button(a, 'Close station panel')
    await app.inspect(a, outlet().pad)
  }

  for (const p of tabs) await app.inspect(p, outlet().pad)
  await shown(b, 'Admit visit', false)
  await shown(b, 'Limit to 60 kW', false)
  await operate('Admit visit', {
    kind: 'admission', visit: 'tour', attempt: outlet().attempt, allow: true,
  }, 'pending')
  await operate('Limit to 60 kW', { kind: 'limit', kw: 60, until: null })
  external(40)
  await interval(720, 40, 0.45, 'Flat')
  await operate('Clear cap', { kind: 'limit', kw: null, until: null })
  await interval(750, 40, 0.45, 'Flat')
  external(null)
  await interval(751, 138, 0.45, 'Flat')
  await operate('Limit to 60 kW', { kind: 'limit', kw: 60, until: null })
  external(40)
  await interval(810, 40, 0.45, 'Flat')
  // Reverse the clearing order. Keep the operator setting through the import test.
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
  await choose('TOU-Linked', 1)
  await interval(1785, 138, 0.30, 'TOU-Linked')
  assert.equal(station().local_seconds, 32399.5)
  await interval(1815, 138, 0.55, 'TOU-Linked', true)
  assert.equal(station().local_seconds, 32400.5)
  await interval(2115, 138, 0.55, 'TOU-Linked')
  await choose('Cost-Plus', 2)
  await interval(3015, 138, 0.84, 'Cost-Plus')
  await choose('Surge', 3)
  await interval(3915, 138, 0.35, 'Surge')
  assert.equal(station().property.utilization, 0.5)
  await choose('Flat', 0)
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
  const read = path => JSON.parse(cpo.handle_request(JSON.stringify({ method: 'GET', path }))).body.data
  const charges = read('cdrs')
  assert.equal(charges.length, 1)
  const [bill] = charges
  near(bill.total_energy * 1000, expectedWh, 0.001)
  assert.deepEqual(bill.total_cost, { before_taxes: cents / 100 })
  const record = read('sessions/' + bill.session_id)
  assert.deepEqual(bill.charging_periods, record.charging_periods.map(period => {
    assert.deepEqual(period.dimensions.map(d => d.type), ['ENERGY', 'POWER', 'STATE_OF_CHARGE'])
    return { ...period, dimensions: [period.dimensions[0]] }
  }))
  const prices = new Map(bill.tariffs.map(t => [t.id, t.elements[0].price_components[0].price]))
  assert.deepEqual(bill.charging_periods.map(p => prices.get(p.tariff_id)), [0.45, 0.30, 0.55, 0.84, 0.35, 0.45])
  const dollars = bill.charging_periods.reduce((sum, p) =>
    sum + p.dimensions.find(d => d.type === 'ENERGY').volume * prices.get(p.tariff_id), 0)
  near(dollars, expectedDollars, 0.00001)
  assert.equal(outlet().receipts, 1)
  for (const p of tabs) {
    await button(p, 'Charger details')
    assert.equal((await state(p)).inspector.Revenue, '$2.32')
  }
  app.check()
})

test('solar follows the engine forecast in both tabs after restore', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, {
    networkId: 'sky', nowMs: Date.parse('2027-05-02T15:59:56Z'),
    viewport: { width: 1600, height: 900 },
    sites: [1, 2].map(site => ({
      site, layout: 'FirstStreet', seed: 42, utc_offset_seconds: site === 1 ? 0 : -28800,
      arrivals_until: 0, random_faults: false,
    })),
  })
  app.step(30)
  const kit = { finish: 0, swivel: false }
  app.arrange({ kind: 'build', tool: 'SolarCanopy', tile: [0, 0], kit })
  app.arrange({ kind: 'build', tool: 'BatteryStorage', tile: [0, 2], kit })
  app.arrange({ kind: 'upgrade', id: 'AdvancedPowerManagement' })
  const policy = { kind: 'strategy', control: 'SolarExportPolicy', decrease: false }
  app.arrange(policy)
  let frame = app.step(60 - app.frame.tick)
  const a = await app.join()
  const b = await app.join()
  const { tabs } = app
  const site = () => frame.sites[0]
  async function verify(page, index = 0) {
    await observe(page, frame, index)
    const expected = frame.sites[index]
    const game = await state(page)
    assert.deepEqual(game.weather, expected.weather)
    near(game.solar_kw, expected.property.solar.current_generation_kw, 1e-5)
    near(game.battery_kwh, expected.property.battery.soc_kwh, 1e-5)
    near(game.export_kw, expected.grid.export_kw, 1e-5)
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
  }
  async function publish() {
    frame = await app.advance(30)
    for (const page of tabs) await verify(page)
  }
  const charge = site().property.battery.soc_kwh
  assert.ok(charge > 0)
  assert.equal(site().grid.export_kw, 0)
  for (const page of tabs) await verify(page)
  await tap(b, 'Show energy use')
  await expectReadings(b, {
    'Energy/SolarRating': '25 kW', 'Energy/Supply(1)': '6.3', 'Energy/Use(2)': '6.3',
    'Energy/Use(1)': '—', 'Energy/Battery': 'Charging', 'Energy/Charge': '0%   0.0 / 200 kWh',
  })
  await button(a, 'Manage station')
  await button(a, 'Power controls')
  const { command } = await app.command(a, 'Increase SolarExportPolicy')
  assert.deepEqual(command.action, policy)
  await publish()
  await button(a, 'Close station panel')
  assert.equal(site().weather.current_weather, 'Sunny')
  assert.equal(site().weather.forecast[0], 'Overcast')
  near(site().grid.export_kw, 6.25, 0.01)
  await expectReadings(b, {
    'Energy/Supply(1)': '6.3', 'Energy/Use(1)': '6.3', 'Energy/Use(2)': '—',
    'Energy/Battery': 'At reserve',
  })
  await checkWeatherControl(a, 100)
  const earnings = site().property.meter.total_export_revenue
  app.restart()
  await publish()
  // At 16:00 a 25 kW array has a quarter of its noon sun. Cloud cover
  // reduces that to 60%, including the power the utility actually buys.
  assert.equal(site().local_seconds, 16 * 3600)
  assert.equal(site().weather.current_weather, 'Overcast')
  near(site().grid.export_kw, 25 * 0.25 * 0.6, 1e-4)
  assert.ok(site().property.meter.total_export_revenue > earnings)
  assert.equal(site().property.battery.soc_kwh, charge)
  assert.equal(frame.sites[1].weather.current_weather, 'Sunny')
  await expectReadings(b, {
    'Energy/Supply(1)': '3.7', 'Energy/Use(1)': '3.7', 'Energy/Total': '3.7 kW',
    'Energy/Charge': '0%   0.0 / 200 kWh',
  })
  await tap(b, 'Close Energy')
  await button(a, 'Manage station')
  await button(a, 'Reports')
  await click(a, 'SubTab_Grid & tariffs')
  await expectReadings(a, { 'Solar output': '4/25 kW', 'Battery charge': '0/200 kWh (0%) | idle' })
  await button(a, 'Close station panel')
  for (const page of tabs) await checkWeatherControl(page, 60)
  await app.visit(b, 1)
  await verify(b, 1)
  await checkWeatherControl(b, 100)
  await verify(a)
  assert.equal(app.writes.length, 1, 'weather and station navigation are local')
  app.check()
})

test('grid import preserves the utility ceiling when the operator changes after restore', {
  timeout: mesa ? 750_000 : 240_000,
}, async t => {
  const network_id = 'grid'
  const app = await installedCompany(t, {
    networkId: network_id, nowMs: Date.parse('2027-05-02T08:00:00Z'),
    viewport: { width: 1600, height: 900 },
    sites: [{
      site: 1, layout: 'Express', seed: 42, utc_offset_seconds: 0, arrivals_until: 0, random_faults: false,
    }],
  })
  app.sdk.configureScenario(app.company, { arrivals: [{
    location: 1, tick: 2, visit: 'tour', energy_kwh: 20, patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
  }] })
  await app.advance(900)
  const imposed = app.sdk.operate(app.company, { kind: 'import', location: 1, kw: 45, until: 990 })
  assert.equal(imposed.status, 'applied', imposed.reason)
  let frame = app.step(30)
  const a = await app.join()
  const b = await app.join()
  const { tabs } = app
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
    }
  }
  async function apply(page, kw) {
    const label = kw == null ? 'Clear' : kw + ' kW'
    const { command } = await app.command(page, 'Grid import ' + label)
    assert.deepEqual(command, {
      network_id, site: 1, installation: 0,
      action: { kind: 'operate', input: { kind: 'import', kw, until: kw == null ? null : frame.tick + 27000 } },
    })
  }
  async function publish() {
    frame = await app.advance(30)
  }

  await readings(45, '45 kW   0:02 left', 'None')
  await shown(b, 'Grid import 50 kW', false)
  await shown(a, 'Grid import Clear', false)
  await apply(a, 50)
  assert.match((await state(a)).grid_limits, /Operator   None/)
  app.restart()
  await publish()
  await readings(45, '45 kW   0:01 left', '50 kW   14:59 left')
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(a, 'Network control')
  await shown(b, 'Release control')
  await shown(a, 'Grid import Clear', false)
  await apply(b, null)
  await publish()
  await readings(45, '45 kW   0:00 left', 'None')
  await publish()
  await readings(150, 'None', 'None')
  await apply(b, 25)
  await publish()
  await readings(25, 'None', '25 kW   14:59 left')
  for (const open of [true, false]) {
    const label = open ? 'Open main breaker' : 'Close main breaker'
    await shown(a, label, false)
    const { command } = await app.command(b, label)
    assert.deepEqual(command, { network_id, site: 1, installation: 0,
      action: { kind: 'operate', input: { kind: 'main_breaker', open } },
    })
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
  assert.equal(app.writes.length, 5)
  app.check()
})
