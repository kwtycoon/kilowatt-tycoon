// Reconcile the same late sale through Energy, Reports, a cabinet and
// the journal. The game never supplies a command in this scenario.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { CCS1_BUS } from './company-page.mjs'
import { button, click, key, mesa, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

test('both tabs reconcile a sale, the closing demand estimate and the next utility bill', {
  timeout: mesa ? 900_000 : 300_000,
}, async t => {
  const app = await installedCompany(t, {
    networkId: 'closing-bill',
    sites: ['Express', 'FirstStreet'].map((layout, i) => ({
      layout, site: [24, 41][i], seed: 42, utc_offset_seconds: 0, supervised: false,
      random_faults: false, arrivals_until: 0,
    })),
    nowMs: Date.parse('2027-05-02T23:58:30Z'), viewport: { width: 1600, height: 900 },
  })
  app.sdk.configureScenario(app.company, { arrivals: [{
    location: 24, tick: 1, visit: 'night', energy_kwh: 2,
    patience: 'high', ...CCS1_BUS,
  }] })
  app.step()
  const to = tick => app.advance(tick - app.frame.tick)
  const a = await app.join()
  const b = await app.join()
  await button(a, 'Energy')
  const plan = {
    'Energy/Tariff': 'Off-Peak', 'Energy/ImportRate': '$0.12/kWh',
    'Energy/ExportRate': '$0.04/kWh', 'Energy/DemandRate': '$0.425/kW',
  }
  // The selected operator's 15% demand discount is visible before use.
  await readings(a, { ...plan, 'Energy/Net': '$0.00', 'Energy/Empty': 'Waiting for meter readings' })
  await tap(b, 'Manage station')
  await tap(b, 'Reports')
  await click(b, 'SubTab_Grid & tariffs', true)

  // 150 kW bought at 0.95 power factor, 138 kW delivered at 92% efficiency.
  // 1.553 kWh imported in 60 s averages 93.2 kW. The closing estimate
  // spreads the same energy across a full 900 second utility window.
  const live = (await to(1800)).sites[0]
  assert.equal(live.outlets[1].kw, 138)
  assert.equal(Math.round(live.outlets[1].wh), 1429)
  assert.equal(Math.round(live.energy.imported * 1000), 1553)
  // The bank cools towards the site's overnight ambient temperature.
  const temperature = Math.round(live.property.transformers[0].current_temp_c)
  assert.equal(temperature, 17)
  await readings(a, {
    ...plan, 'Deck/Load': '158 kVA', 'Energy/Load': '158 / 500 kVA', 'Energy/Percent': '32%',
    'Energy/Supply(0)': '150.0', 'Energy/Use(0)': '150.0', 'Energy/Total': '150.0 kW',
    'Energy/Charger(0)': '138.0 kW', 'Energy/Charger(2)': '12.0 kW',
    'Energy/Average': '15 min avg   93.2 kW', 'Energy/Peak': '6.2 kW est.',
    'Energy/Time(0)': '23:58', 'Energy/Time(2)': '23:59', 'Energy/Axis(2)': '94',
    'Energy/DemandCost': '$2.64', 'Energy/EnergyCost': '$0.19',
    'Energy/ExportCredit': '$0.00', 'Energy/Net': '$2.83',
  })
  await readings(b, {
    'Grid draw': '158 kVA', 'Station limit': '500 kVA', 'Charger capacity': '300 kW',
    'Solar output': 'Not installed', 'Battery charge': 'Not installed', Transformer: `${temperature} °C`,
    'Off-peak': '$0.12/kWh', 'On-peak': '$0.28/kWh', 'Monthly demand': '$15.00/kW',
    'Demand average': '15-minute average  93.2 kW  ·  First interval',
    'Peak demand': '6.2 kW est.  ·  $2.64/day', 'Net utility today': '$2.83',
  })
  app.restart()
  const sale = (await to(2699)).sites[0].outlets[1]
  assert.equal(sale.wh, 2000)
  assert.equal(sale.receipts, 1)
  await readings(a, {
    ...plan, 'Energy/Peak': '8.7 kW est.', 'Energy/DemandCost': '$3.70',
    'Energy/EnergyCost': '$0.26', 'Energy/Net': '$3.96', 'Energy/Time(0)': '23:58',
  })
  await readings(b, {
    'Grid draw': '0 kVA', 'Peak demand': '8.7 kW est.  ·  $3.70/day', 'Net utility today': '$3.96',
  })
  await click(b, 'SubTab_Overview', true)
  await readings(b, {
    'Reports/Income': '$0.92', 'Reports/Cash': '$1,000,000.92', 'Reports/Visits': '1',
    'Reports/Energy': '2.0 kWh', 'Reports/Completed': '1', 'Reports/Uptime': '85%',
  })
  await button(a, 'Close Energy')
  await app.inspect(a, [4, 1])
  assert.equal((await state(a)).inspector.Revenue, undefined)
  await shown(a, 'Reboot charger', false)
  await shown(a, 'Dispatch technician', false)
  await button(a, 'Charger details')
  const checkCabinet = async today => {
    const { inspector } = await state(a)
    assert.equal(inspector.Name, 'Charger 02')
    assert.equal(inspector.Meter, 'Cabinet 2\nUncapped  ·  Meter 2000.0 Wh')
    assert.equal(inspector.Today, today)
    assert.equal(inspector.Lifetime, '2.0 kWh')
    assert.equal(inspector.Sessions, '1')
    assert.equal(inspector.Revenue, '$0.92')
  }
  await checkCabinet('2.0 kWh')
  app.restart()
  const closed = await to(2701)
  assert.equal(closed.cash_cents, 99_999_676)
  await readings(b, {
    'Reports/Day': 'DAY 2', 'Reports/Tick(0)': 'D1', 'Reports/Latest': 'Day 1   $1.22',
    'Reports/Stations': '2', 'Reports/Revenue': '-$3.24', 'Reports/Cash': '$999,996.76',
    'Reports/Energy': '0.0 kWh', 'Reports/Income': '$0.00', 'Reports/Visits': '0',
    'Reports/Completed': '1', 'Reports/Uptime': '85%',
  })
  await checkCabinet('0.0 kWh')
  await key(a, 'Escape')
  await shown(a, 'Close inspector')
  assert.equal((await state(a)).inspector.Revenue, undefined)
  await button(a, 'Close inspector')
  await button(a, 'Show energy use')
  await readings(a, {
    ...plan, 'Energy/Net': '$0.00', 'Energy/DemandCost': '$0.00', 'Energy/Load': '0 / 500 kVA',
  })
  await button(a, 'Close Energy')
  await key(a, 'l')
  await tap(b, 'Reports Ledger')
  for (const p of app.tabs) {
    await shown(p, 'Ledger Balances')
    const { ledger } = await state(p)
    assert.equal(ledger['0/Balance'], '$999,996.76')
    for (const [i, [description, change]] of [
      ['Site maintenance', '-$0.25'], ['Site maintenance', '-$0.25'],
      ['Peak demand charge', '-$3.70'], ['Grid electricity', '-$0.26'],
      ['Carbon credits', '$0.30'], ['Post-charge idle fee', '$0.02'],
      ['Charging session', '$0.90'], ['Opening balance', '$1,000,000.00'],
    ].entries()) {
      assert.equal(ledger[i + '/Date'], i < 4 ? '05/03' : '05/02')
      assert.equal(ledger[i + '/Description'], description)
      assert.equal(ledger[i + '/Change'], change)
    }
    await tap(p, 'Ledger Balances')
    await p.waitForFunction(() => window.__kwtycoon_bridge.ledger?.Totals)
    const totals = (await state(p)).ledger
    assert.equal(totals['Assets:Cash'], ledger.Cash)
    assert.equal(totals['Expenses:DemandCharge'], '-$3.70')
    assert.equal(totals['Expenses:Energy'], '-$0.26')
    assert.equal(totals['Income:Charging'], '$0.92')
    assert.equal(totals['Income:CarbonCredits'], '$0.30')
    assert.match(totals.Totals, /^Balanced /)
  }
  assert.deepEqual(app.writes, [])
  app.check()
})
