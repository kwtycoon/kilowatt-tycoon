// Drive the real placement cards. The saved host supplies the equipment
// identity, balance and revision. No tab gets to invent a purchase receipt.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, capture, click, key, mesa, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

const timeout = mesa ? 900_000 : 300_000
const money = dollars => '$' + dollars.toLocaleString('en-US')
const common = { finish: 0, swivel: false }

async function store(t, networkId, outageSeed) {
  const app = await installedCompany(t, {
    networkId,
    sites: ['FirstStreet', 'Express'].map((layout, i) => ({
      layout, site: [24, 41][i], utc_offset_seconds: 0, supervised: false,
      seed: i === 0 ? outageSeed ?? 42 : 42,
      random_faults: i === 0 && outageSeed !== undefined, arrivals_until: 0,
    })),
    nowMs: Date.parse('2027-05-02T12:00:00Z'), viewport: { width: 1600, height: 900 },
  })
  const opening = app.step()
  const [a, b] = [await app.join(), await app.join()]
  async function buy(tool, tile, cost, kit = common) {
    const before = app.frame
    const at = (tool === 'Sell' ? 'Cabinet_' : 'BuildTarget_') + tile.join('_')
    const { command } = await app.command(a, () => click(a, at, true))
    assert.equal(command.site, 24)
    assert.equal(command.installation, before.sites[0].installation)
    assert.deepEqual(command.action, { kind: 'build', tool, tile, kit })
    const after = await app.advance()
    const site = after.sites[0]
    assert.equal(site.installation, command.installation + 1)
    assert.equal(after.cash_cents, before.cash_cents - cost * 100)
    assert.equal(after.sites[1].installation, opening.sites[1].installation)
    for (const p of app.tabs) {
      await readings(p, { 'Deck/Cash': money(after.cash_cents / 100) })
      assert.equal((await state(p)).cash, after.cash_cents / 100)
    }
    return site
  }
  async function restore(count) {
    const { cash_cents, sites } = app.frame
    app.restart()
    const after = await app.advance()
    assert.equal(after.sites[0].installation, sites[0].installation)
    assert.equal(after.cash_cents, cash_cents)
    assert.equal(app.writes.length, count)
    assert.equal(count, sites[0].installation)
    for (const p of app.tabs) await readings(p, { 'Deck/Cash': money(cash_cents / 100) })
    return after.sites[0]
  }
  return { a, b, app, buy, restore }
}

test('compare all charger cards and install the configured leads once on the selected pads', {
  timeout,
}, async t => {
  const { a, b, app, buy, restore } = await store(t, 'cabinets')
  await key(a, 'Digit3')
  await readings(a, {
    'Build/ChargerL2/Price': '$3k', 'Build/ChargerL2/Benefit': 'AC for longer stays',
    'Build/ChargerDCFC50/Price': '$40k', 'Build/ChargerDCFC100/Price': '$60k',
    'Build/ChargerDCFC100/Benefit': 'Includes an ad display',
    'Build/ChargerDCFC150/Price': '$80k', 'Build/ChargerDCFC150/Spec': '1 space  ·  2 leads · CCS1 / NACS',
    'Build/ChargerDCFC350/Price': '$150k', 'Build/ChargerMCS1000/Price': '$300k',
  })
  await capture(a, 'controller', 'charger-connectors')
  await shown(a, 'Factory', false)
  await shown(a, 'Fit swivel guides', false)
  await tap(a, 'Customize charger')
  await shown(a, 'CCS1 + NACS', false)
  await readings(a, { 'Build/ChargerDCFC150/Price': '$80k' })
  await tap(a, 'Orange')
  await tap(a, 'Fit swivel guides')
  await readings(a, {
    'Build/ChargerDCFC150/Price': '$80,170',
    'Build/Kit': 'Orange   ·   30% less latch wear, 45% less wave flex',
  })
  await capture(a, 'controller', 'charger-customize')
  await tap(a, 'Back to connectors')
  await shown(a, 'Orange', false)
  await tap(a, 'CCS1 + NACS')
  await readings(a, { 'Build/ChargerDCFC150/Price': '$80,920' })
  assert.equal((await state(b)).selected_build_tool, null)
  assert.deepEqual(app.writes, [])
  const fitted = []
  async function install(model, tile, price, rating, leads, kit = common) {
    const site = await buy('Charger' + model, tile, price, kit)
    const index = site.outlets.findIndex(o => o.pad.join() === tile.join())
    assert.ok(index >= 0)
    const actual = site.outlets[index]
    assert.deepEqual(actual.leads, leads)
    assert.equal(actual.rating, rating)
    assert.equal(actual.finish, kit.finish)
    const guides = site.property.cabinets[index].connectors.reinforced_guide
    assert.deepEqual(guides, [kit.swivel, kit.swivel])
    fitted.push(actual)
    await app.inspect(b, tile, true)
    const { inspector } = await state(b)
    assert.match(inspector.Connector, new RegExp(leads[0].toUpperCase()))
    await shown(b, 'Inspect connector B', leads.length === 2)
    if (leads.length === 2) {
      assert.match(inspector.Connector, / A /)
      assert.match(inspector.ConnectorB, new RegExp(leads[1].toUpperCase() + ' B'))
    } else {
      assert.doesNotMatch(inspector.Connector, / [AB] /)
      assert.ok(!inspector.ConnectorB)
    }
    assert.match(inspector.Meter, /Meter 0.0 Wh/)
    await capture(b, 'observer', 'installed-' + model)
    await tap(b, 'Close inspector')
  }
  await install('DCFC150', [6, 5], 80920, 150, ['Ccs1', 'Nacs'], { wiring: 'Mixed', finish: 2, swivel: true })
  await key(a, 'Digit1')
  await shown(a, 'CCS1 + NACS', false)
  await capture(a, 'controller', 'ac-connectors')
  await tap(a, 'Customize charger')
  await tap(a, 'Fit swivel guides')
  await tap(a, 'Teal')
  await key(a, 'Escape')
  await tap(a, 'NACS')
  await readings(a, { 'Build/ChargerL2/Price': '$3,125' })
  await install('L2', [6, 9], 3125, 11.5, ['Nacs'], { wiring: 'Nacs', finish: 1, swivel: false })
  await key(a, 'Digit2')
  await shown(a, 'NACS', false)
  await shown(a, 'CCS1', false)
  await readings(a, { 'Build/ChargerDCFC50/Connector': '2 × CCS1' })
  await tap(a, 'Customize charger')
  await tap(a, 'Factory')
  await tap(a, 'Back to connectors')
  await install('DCFC50', [8, 5], 40000, 50, ['Ccs1', 'Ccs1'])
  await click(a, 'BuildTool_ChargerDCFC100', true)
  await install('DCFC100', [10, 5], 60000, 100, ['Ccs1'])
  await key(a, 'Digit4')
  await tap(a, 'NACS')
  await readings(a, { 'Build/ChargerDCFC350/Price': '$151,500' })
  await install('DCFC350', [10, 9], 151500, 350, ['Nacs', 'Nacs'], { ...common, wiring: 'Nacs' })
  await key(a, 'Minus')
  await buy('Sell', [8, 5], -20000)
  await click(a, 'BuildTool_ChargerMCS1000', true)
  await shown(a, 'MCS', false)
  await readings(a, { 'Build/ChargerMCS1000/Connector': 'MCS' })
  await capture(a, 'controller', 'mcs-connector')
  await install('MCS1000', [8, 5], 300000, 1000, ['Mcs'])
  const restored = await restore(7)
  for (const original of fitted) {
    const current = restored.outlets.find(o => o.pad.join() === original.pad.join())
    if (original.rating === 50) {
      assert.notDeepEqual(current.charger_id, original.charger_id)
    } else {
      assert.deepEqual(current.charger_id, original.charger_id)
      assert.deepEqual(current.leads, original.leads)
      assert.equal(current.finish, original.finish)
    }
  }
  assert.equal(restored.outlets.length, 8)
  app.check()
})

test('all four transformer sizes, solar, a canopy and storage change the same station', {
  timeout,
}, async t => {
  const { a, b, app, buy, restore } = await store(t, 'infrastructure')
  await key(a, 'Digit5')
  await readings(a, {
    'Build/Transformer100kVA/Price': '$25k', 'Build/Transformer500kVA/Price': '$50k',
    'Build/Transformer1000kVA/Price': '$80k', 'Build/Transformer2500kVA/Price': '$175k',
    'Build/SolarCanopy/Price': '$24k', 'Build/PhotovoltaicCanopy/Price': '$18k',
    'Build/BatteryStorage/Price': '$50k', 'Build/BatteryStorage/Benefit': '100 kW charge & discharge  ·  2×2',
  })
  await tap(b, 'Energy')
  const bank = [500]
  for (const [shortcut, rating, tile, price] of [
    [null, 100, [0, 1], 25000], [5, 500, [0, 4], 50000],
    [6, 1000, [0, 7], 80000], [7, 2500, [3, 1], 175000],
  ]) {
    const tool = 'Transformer' + rating + 'kVA'
    if (shortcut) await key(a, 'Digit' + shortcut)
    else await click(a, 'BuildTool_' + tool)
    const site = await buy(tool, tile, price)
    bank.push(rating)
    assert.deepEqual(site.property.transformers.map(t => t.rating_kva), bank)
  }
  await key(a, 'Digit0')
  const { battery } = (await buy('BatteryStorage', [6, 1], 50000)).property
  assert.equal(battery.capacity_kwh, 200)
  assert.equal(battery.max_charge_kw, 100)
  assert.equal(battery.max_discharge_kw, 100)
  await readings(b, { 'Energy/Charge': '0%   0.0 / 200 kWh' })
  await key(a, 'Digit8')
  await buy('SolarCanopy', [9, 1], 24000)
  await readings(b, { 'Energy/SolarRating': '25 kW', 'Energy/Battery': 'Charging' })
  await key(a, 'Digit9')
  await readings(a, { 'Build/PhotovoltaicCanopy/Benefit': '15% fewer random faults' })
  const covered = await buy('PhotovoltaicCanopy', [4, 5], 18000)
  assert.deepEqual(covered.lot.photovoltaic_canopies[0].covered_charger_positions, [[4, 5]])
  const site = await restore(7)
  assert.equal(site.property.solar.installed_kw_peak, 31)
  assert.ok(site.property.battery.soc_kwh > 0)
  await readings(b, {
    'Energy/SolarRating': '31 kW', 'Energy/Supply(1)': '31.0', 'Energy/Use(2)': '31.0',
  })
  await tap(b, 'Close Energy')
  await app.inspect(b, [4, 5], true)
  assert.equal((await state(b)).inspector.Coverage, 'PV canopy 6 kW peak  ·  −15% random faults')
  app.check()
})

test('amenity prices, wait benefits, hourly charges and radio installations survive a refit', {
  timeout,
}, async t => {
  // The entrance mast on First Street #24 loses mobile service 3.26 s in.
  // Use the real host clock so the clients see the loss and the backup.
  const { a, b, app, buy, restore } = await store(t, 'amenities', 299050)
  assert.equal(app.frame.sites[0].property.radio.internet_down, false)
  await a.bringToFront()
  const down = await app.advance(4 * app.sdk.TICK_HZ)
  assert.equal(down.sites[0].property.radio.internet_down, true)
  assert.equal(down.sites[1].property.radio.internet_down, false)
  await tap(a, 'View RF booster')
  await readings(a, {
    'Deck/Bays': '0 charging  ·  0 ready  ·  3 offline',
    'Build/RfBooster/Price': '$25k', 'Build/RfBooster/Spec': '1 free tile  ·  0 installed',
  })
  assert.ok(!(await state(a)).elements.BuildTool_SecuritySystem?.width)
  await app.inspect(b, [4, 5], true)
  await b.waitForFunction(() => window.__kwtycoon_bridge.inspector.Status === 'Site internet down')
  assert.match((await state(b)).inspector.Guidance, /RF booster/)
  await button(b, 'Close inspector')
  assert.equal(app.writes.length, 0, 'reviewing backup options is free')
  await click(a, 'BuildTool_RfBooster')
  const online = await buy('RfBooster', [10, 6], 25000)
  assert.equal(online.property.radio.internet_down, false)
  for (const page of app.tabs) {
    await page.waitForFunction(() => window.__kwtycoon_bridge.notices.includes('Site back online'))
    assert.ok((await state(page)).notices.includes('Site offline'))
    await shown(page, 'View RF booster', false)
    await readings(page, { 'Deck/Bays': '0 charging  ·  3 ready' })
  }
  await click(a, 'SubTab_Amenities', true)
  await tap(b, 'Manage station')
  await tap(b, 'Running costs')
  await readings(b, { Amenities: '$0/hr' })
  let charges = 0
  for (const [kind, tile, cost, reduction, hourly] of [
    ['Restaurant', [0, 0], 150000, 50, 35], ['LoungeSnacks', [5, 0], 50000, 30, 15],
    ['WifiRestrooms', [10, 0], 15000, 15, 5], ['DriverRestLounge', [0, 5], 25000, 40, 10],
  ]) {
    const tool = 'Amenity' + kind
    await readings(a, {
      ['Build/' + tool + '/Price']: '$' + cost / 1000 + 'k',
      ['Build/' + tool + '/Benefit']: 'Patience loss −' + reduction + '%  ·  $' + hourly + '/hr',
    })
    await click(a, 'BuildTool_' + tool, true)
    await buy(tool, tile, cost)
    charges += hourly
    await readings(b, { Amenities: '$' + charges + '/hr' })
    assert.match((await state(a)).readings['Build/' + tool + '/Spec'], /1 built$/)
  }
  await click(a, 'SubTab_Security & RF')
  const site = await restore(5)
  assert.equal(site.property.radio.boosters.length, 1)
  assert.deepEqual(site.property.strategy.amenity_counts, [1, 1, 1, 1])
  await readings(a, { 'Build/RfBooster/Spec': '1 free tile  ·  1 installed' })
  await readings(b, { 'Station service costs': '$75.00/hr', Amenities: '$65/hr' })
  app.check()
})
