import assert from 'node:assert/strict'
import { test } from 'node:test'
import { mesa, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

// The first hourly roll for Express #24 with seed 424 starts a generator
// trip five seconds before the local billing period closes. Advance only
// the installed authority, without editing a snapshot or checkpoint.
test('a power shortcut crossing midnight cannot apply an expired offer', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, {
    networkId: 'expired', nowMs: Date.parse('2027-05-02T22:59:55Z'),
    sites: [{ layout: 'Express', site: 24, seed: 424, utc_offset_seconds: 0,
      supervised: true, random_faults: false, arrivals_until: 0 }],
  })
  const hz = app.sdk.TICK_HZ
  app.step(hz)
  app.arrange({ kind: 'upgrade', id: 'AdvancedPowerManagement' })
  for (let i = 2; i < 3600; i++) app.company.step(hz)
  const opening = app.step(hz - 1)
  assert.equal(opening.tick, 3600 * hz)
  assert.equal(opening.sites[0].property.grid_events.active_event, null)
  const a = await app.join()
  const b = await app.join()
  const live = await app.advance()
  const notice = live.company.activity.at(-1)
  assert.equal(live.sites[0].property.grid_events.active_event, 'GeneratorTrip')
  assert.deepEqual(notice.event.Grid, { event: 'GeneratorTrip', active: true })
  await shown(a, 'Sell to grid')
  await shown(b, 'Sell to grid', false)
  await tap(b, 'Review power controls')
  await shown(b, 'Increase PowerDensity')
  await tap(b, 'Close station panel')
  await tap(b, 'Show energy use')
  // A generator trip multiplies the live purchase and export tariffs
  // by 1.3 and 4 respectively. The utility closes the offer at midnight.
  await readings(b, {
    'Energy/Tariff': 'Generator Trip → 00:00  ·  Off-Peak',
    'Energy/ImportRate': '$0.156/kWh', 'Energy/ExportRate': '$0.16/kWh',
  })
  assert.deepEqual(app.writes, [])
  const { command, outcome } = await app.command(a, 'Sell to grid', 'rejected', {
    before: () => {
      for (let i = 0; i < 5; i++) app.step(hz)
    },
  })
  assert.deepEqual(command.action, { kind: 'power_offer', sequence: notice.sequence })
  assert.match(outcome.reason, /billing period changed/)
  const expired = await app.advance()
  assert.equal(expired.sites[0].property.grid_events.active_event, null)
  await readings(b, {
    'Energy/Tariff': 'Off-Peak', 'Energy/ImportRate': '$0.12/kWh', 'Energy/ExportRate': '$0.04/kWh',
  })
  for (const p of app.tabs) await shown(p, 'Sell to grid', false)
  assert.equal((await state(b)).activity.filter(e => e.detail === outcome.reason).length, 0)
  app.restart()
  assert.equal(app.sdk.executeGame(app.company, command).status, 'rejected')
  await app.resync()
  const after = (await app.advance()).sites[0].property
  const before = live.sites[0].property
  assert.equal(after.battery.mode, before.battery.mode)
  assert.equal(after.strategy.solar_export_policy, before.strategy.solar_export_policy)
  assert.ok(!app.frame.company.activity.some(e => e.event.PowerApplied))
  assert.equal(app.writes.length, 1)
  app.check()
})

// The same cabinet can fail again before the HTTP receipt for the first
// dispatch reaches its player. The newer job owns the live feedback line.
test('a delayed repair receipt cannot complete the next incident on that charger', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, {
    networkId: 'repairs', sites: [
      { site: 24, layout: 'Express', seed: 42, supervised: true,
        utc_offset_seconds: 0, random_faults: false, arrivals_until: 0 },
    ],
  })
  const charger = app.sdk.readEquipment(app.company)[0].id
  app.sdk.configureScenario(app.company, {
    faults: [1, 1550].map(tick => ({ tick, charger, fault: 'ground_fault' })),
    technician: { available_from: 1, available_until: 9000, travel_ticks: 150, repair_ticks: 600 },
  })
  assert.equal(app.sdk.executeGame(app.company, {
    network_id: 'repairs', site: 24, installation: 0, action: { kind: 'upgrade', id: 'OemDetect' },
  }).status, 'applied')
  app.step()
  const a = await app.join()
  const b = await app.join()
  const at = tick => app.advance(tick - app.frame.tick)
  const pending = (page, text) => page.waitForFunction(text =>
    window.__kwtycoon_bridge.feedback?.includes(text), text)
  const start = await at(390)
  for (const p of app.tabs) {
    await tap(p, 'View charger')
    await shown(p, 'Close inspector')
    assert.match((await state(p)).inspector.Meter, /Cabinet 1/)
  }
  assert.deepEqual(app.writes, [])
  const old = await app.command(a, 'Dispatch technician', 'pending', { defer: true })
  assert.equal(old.command.action.incident, start.sites[0].incidents[0])
  const again = await at(2400)
  const [job] = Object.values(again.calendar.orders)
  assert.equal(job.status, 'Resolved')
  const incident = again.sites[0].incidents[0]
  assert.notEqual(incident, job.incident)
  assert.ok(again.sites[0].outlets[0].fault_reported)
  const current = await app.command(a, 'Dispatch technician', 'pending')
  assert.equal(current.command.action.incident, incident)
  await pending(a, 'Service requested')
  const working = await at(2610)
  const second = frame => Object.values(frame.calendar.orders).find(o => o.incident === incident)
  assert.equal(second(working).status, 'OnSite')
  await old.deliver()
  for (const p of app.tabs) {
    const tab = await state(p)
    assert.doesNotMatch(tab.feedback ?? '', /Repair complete/)
    assert.ok(tab.inspector.Meter.includes('Job ' + incident + ' · On site'), tab.inspector.Meter)
    assert.equal(tab.activity.filter(x => x.detail === 'Repair complete').length, 1)
  }
  const done = await at(4500)
  await pending(a, 'Repair complete')
  assert.equal(second(done).status, 'Resolved')
  assert.equal(done.postings, start.postings + 2)
  assert.deepEqual([job.invoice_cents, second(done).invoice_cents], [20_104, 20_083])
  assert.equal(done.cash_cents, start.cash_cents - job.invoice_cents - second(done).invoice_cents)
  assert.doesNotMatch((await state(b)).feedback ?? '', /Repair complete/)
  assert.equal(app.writes.length, 2)
  app.check()
})
