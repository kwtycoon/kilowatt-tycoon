import assert from 'node:assert/strict'
import { test } from 'node:test'
import { installedCompany } from './installed-company.mjs'
import { button, click, mesa, readings as expectReadings, shown, state, tap } from './game-page.mjs'
import { near, observe } from './company-page.mjs'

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
