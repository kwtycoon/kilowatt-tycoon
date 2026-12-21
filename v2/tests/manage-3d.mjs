// Every displayed step is checked before the next press. The solo save
// has one AC cabinet. The installed First Street starter has three.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, feedback, key, mesa, paint, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

const reading = (page, name, value) => readings(page, { [name]: value })
const strategy = (page, control, value) => reading(page, 'Strategy/' + control, value)

async function exercise(t, app, owner, observer) {
  const pages = observer ? [owner, observer] : [owner]
  // Mouse and keyboard input need one focused tab. Reading two HUDs does not.
  const check = fn => Promise.all(pages.map(page => fn(page)))
  const all = async fn => { for (const page of pages) await fn(page) }
  const count = observer ? 3 : 1
  const edits = new Set()
  const before = app.frame.sites[1].property
  const select = (page, name) => (page === observer ? tap : button)(page, name)
  const open = async name => all(async page => {
    await select(page, 'Manage station')
    await select(page, name)
    await shown(page, 'Close station panel')
  })
  const close = () => all(page => select(page, 'Close station panel'))

  async function press(label, expected) {
    // Tap repeated adjustments in both modes. Keep mouse purchases,
    // menu navigation and drag checks. Check every step before the next.
    const trigger = expected.kind === 'strategy' ? () => tap(owner, label) : label
    if (!observer) return typeof trigger === 'function' ? trigger() : button(owner, trigger)
    const n = app.writes.length
    const { command } = await app.command(owner, trigger)
    assert.deepEqual(command.action, expected)
    const next = await app.advance()
    assert.equal(app.writes.length, n + 1, label)
    const other = next.sites[1].property
    assert.deepEqual(other.strategy, before.strategy)
    assert.deepEqual(other.upgrades, before.upgrades)
    assert.deepEqual(other.battery, before.battery)
  }
  async function adjust(control, next, decrease = false) {
    edits.add(control)
    await press((decrease ? 'Decrease ' : 'Increase ') + control, { kind: 'strategy', control, decrease })
    await check(p => strategy(p, control, next))
  }
  async function choose(mode, step) {
    edits.add('PricingMode')
    await press('Select ' + mode, { kind: 'set_strategy', control: 'PricingMode', step })
  }
  async function capture(name) {
    if (!process.env.KWT_HUD_CAPTURES) return
    await all(async page => {
      const role = page === observer ? 'viewer' : observer ? 'owner' : 'solo'
      await page.screenshot({ path: process.env.KWT_HUD_CAPTURES + '/' + role + '-' + name + '.png' })
    })
  }
  async function dragPrice() {
    const label = 'Slide EnergyPrice'
    await shown(owner, label)
    const box = (await state(owner)).elements['Button_' + label]
    const x = box.x + box.width / 2
    const y = box.y + box.height / 2
    const writes = app.writes.length
    const setPrice = (trigger, step) => press(trigger, { kind: 'set_strategy', control: 'EnergyPrice', step })
    // Scrolling vertically across the rail must not set a price on release.
    await owner.bringToFront()
    await owner.mouse.move(x, y)
    await paint(owner)
    await owner.mouse.down()
    await paint(owner)
    await owner.mouse.move(x, y + 35, { steps: 4 })
    await paint(owner)
    await owner.mouse.up()
    await paint(owner)
    await strategy(owner, 'EnergyPrice', '$0.45')
    assert.equal(app.writes.length, writes)
    await owner.mouse.move(x - 40, y)
    await paint(owner)
    await owner.mouse.down()
    await paint(owner)
    // A little vertical drift after horizontal movement is still a drag.
    await owner.mouse.move(x - 20, y, { steps: 2 })
    await paint(owner)
    await owner.mouse.move(x, y + 12, { steps: 2 })
    await paint(owner)
    await strategy(owner, 'EnergyPrice', '$1.05')
    await reading(owner, '30 kWh', '$31.50')
    if (observer) await strategy(observer, 'EnergyPrice', '$0.45')
    assert.equal(app.writes.length, writes)
    await setPrice(() => owner.mouse.up(), 19)
    await check(p => strategy(p, 'EnergyPrice', '$1.05'))
    // The rail is inset by 9 on both sides of a 32-high hit area.
    const rail = box.width - 18 * box.height / 32
    await setPrice(() => owner.touchscreen.tap(x + rail * (7 / 38 - 0.5), y), 7)
    await check(p => strategy(p, 'EnergyPrice', '$0.45'))
  }
  async function refused(p, label, reason) {
    const n = app.writes.length
    const { readings } = await state(p)
    await tap(p, label)
    await feedback(p, reason)
    if (observer) await app.advance()
    assert.equal(app.writes.length, n, label)
    const field = 'Strategy/' + label.split(' ')[1]
    await check(q => reading(q, field, readings[field]))
  }
  async function install(name, id, cost, group) {
    const label = 'Install ' + name
    const cash = (await state(owner)).cash
    await all(async page => {
      await key(page, 'u')
      if (group) await select(page, group)
      await select(page, name)
      await shown(page, label, page === owner)
      const offer = id === 'DynamicPricing'
        ? { 'Upgrade/Current mode': 'Flat', 'Upgrade/With upgrade': '4 pricing modes' }
        : { 'Upgrade/Power density': '50–200%', 'Upgrade/Battery controls': '5 modes' }
      await readings(page, {
        ...offer, 'Upgrade/Title': name,
        'Upgrade/Balance': '$' + (cash - cost).toLocaleString('en-US') + ' after purchase',
      })
    })
    await press(label, { kind: 'upgrade', id })
    await all(async page => {
      await page.waitForFunction(cash => window.__kwtycoon_bridge.cash === cash, cash - cost)
      await shown(page, label, false)
      await key(page, 'Escape')
      await key(page, 'Escape')
    })
  }
  await open('Pricing')
  await check(p => shown(p, 'Select Surge', false))
  await dragPrice()
  if (observer) await refused(observer, 'Slide EnergyPrice', 'View only')
  if (observer) await refused(observer, 'Increase EnergyPrice', 'View only')
  await adjust('EnergyPrice', '$0.50')
  await adjust('IdleFee', '$0.55')
  await adjust('VideoAdPrice', '$2.50/hr')
  await check(p => readings(p, {
    '30 kWh': '$15.00', 'Idle example': '$2.75 for 5 minutes plugged in after charging',
    'Ad interest': '75% chance of finding an advertiser',
  }))
  await close()
  await install('Dynamic Pricing Engine', 'DynamicPricing', 15_000)
  await open('Pricing')
  await choose('TOU-Linked', 1)
  await check(p => shown(p, 'Increase EnergyPrice', false))
  await adjust('TouOffPeakPrice', '$0.35')
  await adjust('TouOnPeakPrice', '$0.60')
  await check(p => reading(p, 'Current price', '$0.35/kWh'))
  await choose('Cost-Plus', 2)
  await check(p => shown(p, 'Increase TouOnPeakPrice', false))
  await adjust('CostPlusMarkup', '225%')
  await adjust('CostPlusFloor', '$0.25')
  await adjust('CostPlusCeiling', '$1.10')
  await check(p => reading(p, 'Current price', '$0.39/kWh'))
  await capture('cost-plus')
  await choose('Surge', 3)
  await check(p => shown(p, 'Increase CostPlusFloor', false))
  await adjust('SurgeBasePrice', '$0.40')
  await adjust('SurgeMultiplier', '1.6x')
  await adjust('SurgeThreshold', '80%')
  await check(p => reading(p, 'Current price', '$0.40/kWh'))
  await choose('Flat', 0)
  await check(p => strategy(p, 'EnergyPrice', '$0.50'))
  await capture('flat')
  await close()
  t.diagnostic('All four price modes passed')

  await open('Power controls')
  await refused(owner, 'Increase PowerDensity', 'Requires Advanced Power Management')
  await close()
  await install('Advanced Power Management', 'AdvancedPowerManagement', 25_000, 'Power')
  await open('Power controls')
  if (observer) await refused(observer, 'Increase BessMode', 'View only')
  const n = app.writes.length
  await all(async page => {
    await select(page, 'Explain PowerDensity')
    await reading(page, 'Help/PowerDensity', 'Higher power speeds up charging but increases heat and demand charges.')
    await select(page, 'Explain PowerDensity')
    await page.waitForFunction(() => !window.__kwtycoon_bridge.readings['Help/PowerDensity'])
    await strategy(page, 'PowerDensity', '100%')
  })
  assert.equal(app.writes.length, n)
  await adjust('PowerDensity', '105%')
  await adjust('PeakShaveThreshold', '70%')
  for (const mode of ['TOU Arbitrage', 'Grid Export', 'Backup', 'Manual', 'Peak Shaving']) {
    await adjust('BessMode', mode)
    await check(p => shown(p, 'Increase PeakShaveThreshold', mode === 'Peak Shaving'))
  }
  await check(p => strategy(p, 'PeakShaveThreshold', '70%'))
  for (const policy of ['Excess Only', 'Max Export', 'Never']) await adjust('SolarExportPolicy', policy)
  await close()
  t.diagnostic('Charging, all battery modes and solar policies passed')

  await open('Running costs')
  if (observer) await refused(observer, 'Increase WarrantyTier', 'View only')
  await adjust('Maintenance', '$5', true)
  await adjust('Maintenance', '$0', true)
  await refused(owner, 'Decrease Maintenance', 'Already at minimum')
  await adjust('Maintenance', '$5')
  for (const [name, perCharger, detail] of [
    ['Standard', 40, 'No theft'], ['Full', 65, 'including theft'], ['Premium', 130, '80% of labor'],
  ]) {
    await adjust('WarrantyTier', name)
    const premium = count * perCharger
    await check(async page => {
      await reading(page, 'Warranty premium', '$' + premium + '/mo')
      await reading(page, 'Station service costs', '$' + (5 + premium / 720).toFixed(2) + '/hr')
      await reading(page, 'Amenities', '$0/hr')
      assert.ok((await state(page)).readings['Warranty coverage'].includes(detail))
    })
  }
  assert.equal(edits.size, 18)
  await close()
}

async function closeDay(app) {
  const { TICK_HZ } = app.sdk
  await app.advance(300 * TICK_HZ - app.frame.tick - 1)
  const [first, second] = app.frame.sites.map(site => site.property.costs)
  // Five minutes, no traffic. Maintenance was reduced from $10 to $5/hr
  // on one lot. Its three AC cabinets have $390/mo of Premium coverage.
  assert.deepEqual(first.map(cost => Math.round(cost * 100)), [42, 0, 4])
  assert.deepEqual(second.map(cost => Math.round(cost * 100)), [83, 0, 0])
  app.restart()
  const closed = await app.advance(2)
  assert.equal(closed.cash_cents, 95_999_871)
  // The utility period posts on the first interval of May 3. The closed
  // May 2 bar includes the two upgrades. Net income also includes May 3.
  const { records } = closed.company.game.daily_history
  assert.equal(records.length, 1)
  assert.equal(records[0].day, 2)
  assert.equal(records[0].financials.upgrades, 40_000)
  assert.equal(records[0].financials.maintenance, 0)
  assert.equal(closed.company.game.ledger.current_date, '2027-05-03')
  app.restart()
  const again = await app.advance(TICK_HZ)
  assert.deepEqual(again.company.game.ledger, closed.company.game.ledger)
  for (const [i, page] of app.tabs.entries()) {
    const select = i === 0 ? button : tap
    await select(page, 'Manage station')
    await select(page, 'Running costs')
    await reading(page, 'Company operating expenses to date', '$1.29')
    await select(page, 'Back to Manage')
    await select(page, 'Reports')
    await readings(page, {
      'Reports/Cash': '$959,998.71', 'Reports/Revenue': '-$40,001.29', 'Reports/Income': '$0.00',
      'Reports/Visits': '0', 'Reports/Missed': '0', 'Reports/Energy': '0.0 kWh',
      'Reports/Day': 'DAY 2', 'Reports/Stations': '2', 'Reports/Tick(0)': 'D1',
      'Reports/Latest': 'Day 1   -$40,000.00',
    })
    await select(page, 'Close station panel')
    await key(page, 'l')
    await shown(page, 'Ledger Balances')
    const { ledger } = await state(page)
    assert.equal(ledger.Cash, '$959,998.71')
    assert.equal(ledger['0/Balance'], ledger.Cash)
    for (const [i, [description, change]] of [
      ['Site maintenance', '-$0.83'], ['Warranty premium', '-$0.04'], ['Site maintenance', '-$0.42'],
      ['Site upgrade', '-$25,000.00'], ['Site upgrade', '-$15,000.00'], ['Opening balance', '$1,000,000.00'],
    ].entries()) {
      assert.equal(ledger[i + '/Date'], i < 3 ? '05/03' : '05/02')
      assert.equal(ledger[i + '/Description'], description)
      assert.equal(ledger[i + '/Change'], change)
    }
    await tap(page, 'Ledger Balances')
    await page.waitForFunction(() => window.__kwtycoon_bridge.ledger?.Totals)
    const totals = (await state(page)).ledger
    assert.equal(totals['Expenses:Maintenance'], '-$1.25')
    assert.equal(totals['Expenses:Warranty'], '-$0.04')
    assert.equal(totals['Expenses:Upgrades'], '-$40,000.00')
    assert.equal(totals['Assets:Cash'], ledger.Cash)
    assert.match(totals.Totals, /^Balanced /)
  }
}

for (const connected of [false, true]) {
  const mode = connected ? 'installed controller and observer' : 'saved solo'
  test(mode + ' see every station setting, lock, mode and cost', {
    timeout: mesa ? 1_200_000 : 360_000,
  }, async t => {
    const app = await installedCompany(t, {
      networkId: 'strategy', nowMs: Date.parse('2027-05-02T23:55:00Z'), viewport: { width: 1280, height: 850 },
    })
    app.step()
    if (connected) {
      const a = await app.join()
      const b = await app.join()
      await b.setViewportSize({ width: 844, height: 450 })
      await exercise(t, app, a, b)
      app.restart()
      const { sites, cash_cents } = await app.advance()
      assert.equal(cash_cents, 96_000_000)
      const { strategy: s, battery } = sites[0].property
      assert.deepEqual(s.pricing.tou, { off_peak_price: 0.35, on_peak_price: 0.60 })
      assert.deepEqual(s.pricing.cost_plus, { markup_pct: 225, floor: 0.25, ceiling: 1.10 })
      assert.deepEqual(s.pricing.surge, { base_price: 0.40, multiplier: 1.6, threshold: 0.80 })
      assert.equal(s.pricing.flat.price_kwh, 0.50)
      assert.equal(s.maintenance_investment, 5)
      assert.equal(s.warranty_tier, 'Premium')
      assert.equal(s.target_power_density, 1.05)
      assert.equal(battery.peak_shave_threshold, 0.70)
      await closeDay(app)
    } else {
      await exercise(t, app, await app.solo())
      assert.deepEqual(app.writes, [])
    }
    app.check()
  })
}
