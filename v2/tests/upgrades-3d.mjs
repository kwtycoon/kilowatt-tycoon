// Compare each connected upgrade with its actual effect or unlock. The
// pricing and storage cards are exercised with their settings in manage.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, key, mesa, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

test('buy monitoring, demand and thermal upgrades with a second player comparing each quote', {
  timeout: mesa ? 900_000 : 300_000,
}, async t => {
  const app = await installedCompany(t, {
    networkId: 'offers', viewport: { width: 1600, height: 900 },
  })
  const start = app.step()
  const a = await app.join()
  const b = await app.join()
  const both = async fn => { for (const page of app.tabs) await fn(page) }
  const choose = label => both(page => page === a ? button(page, label) : tap(page, label))
  const compare = fields => both(page => readings(page, Object.fromEntries(
    Object.entries(fields).map(([field, value]) => ['Upgrade/' + field, value]),
  )))
  const up = () => app.frame.sites[0].property.upgrades
  async function install(id, name, cost) {
    const verb = id === 'DemandBoost' ? 'Activate ' : 'Install '
    const offer = verb + name
    await shown(b, offer, false)
    const cash = app.frame.cash_cents / 100 - cost
    await compare({ Title: name, Balance: '$' + cash.toLocaleString('en-US') + ' after purchase' })
    const { command } = await app.command(a, offer)
    assert.deepEqual(command.action, { kind: 'upgrade', id })
    const after = await app.advance()
    assert.equal(after.cash_cents, cash * 100)
    assert.deepEqual(after.sites[1].property.upgrades, start.sites[1].property.upgrades)
    await both(async p => {
      await shown(p, offer, false)
      assert.equal((await state(p)).cash, cash)
    })
    return command
  }

  await both(async p => {
    await key(p, 'u')
    for (const label of ['Security', 'Cyber Firewall', 'Agentic SOC']) await shown(p, label, false)
  })
  await choose('Maintenance')
  await choose('O&M: Optimize')
  await compare({ Action: 'View O&M: Detect', 'Repair time': '−25%', 'Reliability recovery': '2.0×' })
  await shown(a, 'Install O&M: Optimize', false)
  await choose('View O&M: Detect')
  await compare({ 'Fault detection': '10 sec', 'Reliability recovery': '1.5×' })
  assert.deepEqual(app.writes, [])
  const detect = await install('OemDetect', 'O&M: Detect', 5000)
  assert.equal(up().oem_tier, 'Detect')
  await choose('View Optimize')
  await install('OemOptimize', 'O&M: Optimize', 20000)
  assert.equal(up().oem_tier, 'Optimize')
  await choose('Back to upgrades')
  await choose('Power')
  await choose('Smart Load Shedding')
  await compare({ 'Starts reducing power': '75 °C', 'At 90 °C': '25% power' })
  await install('SmartLoadShedding', 'Smart Load Shedding', 8000)
  assert.ok(up().has_smart_load_shedding)
  await choose('Power report')
  await both(p => readings(p, { 'Grid draw': '0 kVA' }))
  await choose('Close station panel')

  await both(p => key(p, 'u'))
  await choose('Marketing Campaign')
  await compare({ 'Demand now': '100%', 'With upgrade': '110%' })
  await install('Marketing', 'Marketing Campaign', 3000)
  await compare({ 'Campaign bonus': '+10%', 'Demand now': '110%' })
  await choose('View Demand Blitz')
  await compare({ 'Demand now': '110%', 'With upgrade': '220%' })
  const blitz = await install('DemandBoost', 'Demand Blitz', 500)
  await compare({ 'Demand now': '220%', 'After Blitz': '110%', Balance: '4h 00m remaining' })
  app.restart()
  for (const command of [detect, blitz]) {
    assert.equal(app.sdk.executeGame(app.company, command).status, 'rejected')
  }
  // Run one full minute plus one second so the rounded clock visibly advances.
  await app.advance(61 * app.sdk.TICK_HZ)
  await compare({ Balance: '3h 58m remaining' })
  assert.equal(app.frame.cash_cents, start.cash_cents - 3_650_000)
  assert.ok(up().has_marketing && up().has_smart_load_shedding)
  assert.equal(up().oem_tier, 'Optimize')
  assert.ok(!up().has_agentic_soc && !up().has_cyber_firewall)
  assert.equal(app.writes.length, 5)
  await tap(b, 'Close upgrades')
  await shown(b, 'Back to upgrades', false)
  await shown(a, 'Back to upgrades')
  await key(a, 'Escape')
  await shown(a, 'Demand Blitz')
  await key(a, 'Escape')
  await shown(a, 'Close upgrades', false)
  app.check()
})
