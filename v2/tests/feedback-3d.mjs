// Deliver a real admission receipt after another player has taken over.
// Exercise both tab-local history and company activity on the installed page.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, key, mesa, paint, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

const arrival = (location, tick, visit) => ({
  location, tick, visit, energy_kwh: 8, patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
})

const unread = (page, count) => page.waitForFunction(n => window.__kwtycoon_bridge.unread === n, count)
const once = (page, name) => page.waitForFunction(title =>
  window.__kwtycoon_bridge.notices.filter(value => value === title).length === 1, name)

async function contact(app, index, deadline) {
  const outlet = () => app.frame.sites[index].outlets[1]
  while (app.frame.tick < deadline && !outlet().awaiting_admission) app.step(app.sdk.TICK_HZ)
  assert.ok(outlet().awaiting_admission)
  await app.advance()
  return outlet()
}

test('a handoff drops an old admission reply and resync preserves each bell independently', {
  timeout: mesa ? 900_000 : 300_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'alerts', layout: 'Express' })
  app.sdk.configureScenario(app.company, { arrivals: [
    arrival(24, 2, 'first'), arrival(41, 1500, 'second'),
  ] })
  app.step()
  const a = await app.join()
  const b = await app.join()
  const first = await contact(app, 0, 1400)
  await tap(a, 'Dismiss notification')
  await unread(a, 0)
  await unread(b, 1)
  const original = (await state(b)).activity.find(x => x.unread)
  assert.equal(original.detail, 'Waiting for admission')
  assert.match(original.station, /#24$/)
  app.restart()
  await app.resync()
  for (const p of app.tabs) {
    await shown(p, 'Review visit', false)
    const entries = (await state(p)).activity.filter(x => x.sequence === original.sequence)
    assert.deepEqual(entries, [{ ...original, unread: p === b }])
  }
  await tap(b, 'Notifications')
  await unread(b, 0)
  await key(b, 'Escape')
  assert.deepEqual(app.writes, [])
  t.diagnostic('Dismissal, unread history and full resync passed')

  await app.inspect(a, first.pad)
  const delayed = await app.command(a, 'Admit visit', 'pending', { defer: true })
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(a, 'Network control')
  await shown(b, 'Release control')
  await app.advance(3 * app.sdk.TICK_HZ)
  assert.ok(app.frame.sites[0].outlets[1].charging)
  await delayed.deliver()
  for (const p of app.tabs) {
    const view = await state(p)
    assert.doesNotMatch(view.feedback ?? '', /Admit visit|Charging started/)
    assert.equal(view.activity.filter(n => n.detail.startsWith('Session 1 started')).length, 1)
    assert.equal(view.activity.filter(n => n.detail === 'Visit admitted').length, 1)
  }
  assert.equal(app.writes.length, 1)
  await button(a, 'Close inspector')
  t.diagnostic('Old receipt ignored and charging recorded once')

  await app.visit(b, 1)
  const second = await contact(app, 1, 3000)
  await tap(b, 'Review visit')
  await shown(b, 'Admit visit')
  await shown(a, 'Review visit', false)
  assert.match((await state(b)).inspector.Meter, /second/)
  assert.equal(second.contact.visit, 'second')
  for (const p of app.tabs) {
    const waiting = (await state(p)).activity.find(x => x.detail === 'Waiting for admission')
    assert.match(waiting.station, /#41$/)
    assert.equal(waiting.unread, p === a)
  }
  await button(b, 'Close inspector')
  assert.equal((await state(a)).viewed_site_id, 24)
  await app.resync()
  await unread(a, 1)
  await unread(b, 0)
  assert.equal(app.writes.length, 1)
  app.check()
})

test('host storage failure, retry and recovery reach both tabs once at the same tick', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'storage' })
  const { HostSaveState } = app.sdk
  const opening = app.step()
  const a = await app.join()
  const b = await app.join()
  app.reportSave(1, HostSaveState.Stored)
  await app.resync()
  for (const p of app.tabs) assert.ok(!(await state(p)).notices.some(n => n.startsWith('Host ')))
  app.reportSave(2, HostSaveState.Failed)
  await once(a, 'Host save failed')
  await tap(a, 'Dismiss notification')
  await unread(a, 0)
  await unread(b, 1)
  app.reportSave(3, HostSaveState.Retrying)
  for (const p of app.tabs) await once(p, 'Host retrying save')
  app.restart()
  app.reportSave(4, HostSaveState.Stored)
  for (const p of app.tabs) await once(p, 'Host save restored')
  app.reportSave(2, HostSaveState.Failed)
  await app.resync()
  for (const p of app.tabs) {
    const { notices, game_time } = await state(p)
    assert.deepEqual(notices.filter(n => n.startsWith('Host ')), [
      'Host save restored', 'Host retrying save', 'Host save failed',
    ])
    assert.ok(Math.abs(game_time - opening.sites[0].local_seconds) < 0.01)
    assert.equal(await p.evaluate(() => localStorage.getItem('kwtycoon.company.a')), null)
  }
  assert.deepEqual(app.writes, [])
  app.check()
})

// Use the private host to create the holds. Neither player's inspector is
// a reservation endpoint. They must still see all three ways a hold ends.
test('installed reservations update both inspectors and keep the reason each hold ended', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'holds', layout: 'Express' })
  app.sdk.configureScenario(app.company, { arrivals: [arrival(24, 300, 'booked')] })
  const unit = app.step().sites[0].outlets[1]
  const charger = unit.charger_id
  const a = await app.join()
  const b = await app.join()
  await app.inspect(a, unit.pad)
  await app.inspect(b, unit.pad, true)
  function operate(input, status = 'applied') {
    const result = app.sdk.operate(app.company, { ...input, charger })
    assert.equal(result.status, status, result.reason)
  }
  const hold = (id, until) => operate({ kind: 'reserve', reservation: { id, visit: 'booked', until } })
  async function check(status, detail) {
    assert.equal(app.frame.sites[0].outlets[1].status, status)
    for (const page of app.tabs) {
      await page.waitForFunction(({ status, detail }) => {
        const { inspector, activity } = window.__kwtycoon_bridge
        return (inspector?.Status === 'Reserved') === (status === 'reserved') &&
          activity.some(e => e.detail === detail)
      }, { status, detail })
      const view = await state(page)
      assert.equal(view.inspector.Meter.includes('Reserved,'), status === 'reserved')
      assert.match(view.inspector.Meter, /Meter 0\.0 Wh/)
    }
  }
  hold('cancel', 250)
  await app.advance()
  await check('reserved', 'Reserved')
  operate({ kind: 'cancel_reservation', id: 'unrelated' }, 'rejected')
  await app.advance()
  await check('reserved', 'Reserved')
  operate({ kind: 'cancel_reservation', id: 'cancel' })
  await app.advance()
  await check('available', 'Reservation cancelled')
  hold('expire', 30)
  await app.advance()
  await check('reserved', 'Reserved')
  const extend = {
    kind: 'replace_reservation', target: charger, until: 60,
    expected: { id: 'expire', visit: 'booked', until: 30 },
  }
  operate(extend)
  app.restart()
  operate(extend, 'rejected')
  await app.advance(30)
  await check('reserved', 'Reserved')
  assert.equal(app.frame.sites[0].outlets[1].reservation.until, 60)
  await app.advance(30)
  await check('available', 'Reservation expired')
  operate(extend, 'rejected')
  hold('use', 2900)
  await app.advance()
  await check('reserved', 'Reserved')
  const occupied = await contact(app, 0, 2700)
  assert.equal(occupied.contact.visit, 'booked')
  await check('connected', 'Reservation used')
  for (const p of app.tabs) assert.equal((await state(p)).inspector.Status, 'Awaiting admission')
  // A baseline drops the old selection. Reopen the same physical cabinet.
  await app.resync()
  for (const p of app.tabs) {
    await shown(p, 'Review visit', false)
    await app.inspect(p, unit.pad)
    const { activity, inspector } = await state(p)
    assert.equal(inspector.Status, 'Awaiting admission')
    assert.deepEqual(activity.map(e => e.detail).filter(x => x.startsWith('Reservation ')),
      ['Reservation used', 'Reservation expired', 'Reservation cancelled'])
    // Three holds and one extension. Stale retries never post an event.
    assert.equal(activity.filter(e => e.detail === 'Reserved').length, 4)
  }
  assert.equal(occupied.receipts, 0)
  assert.deepEqual(app.writes, [])
  app.check()
})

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

// A sibling cabinet can be removed while this contact is waiting. Its
// outlet index changes, but its charger and attempt identities remain.
test('review a visit after refit and ignore the late reply on the next visit', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'refit', layout: 'Express' })
  app.sdk.configureScenario(app.company, { arrivals: [
    arrival(24, 2, 'first'), arrival(24, 1800, 'next'),
  ] })
  app.step()
  const a = await app.join()
  const b = await app.join()
  const first = await contact(app, 0, 1400)
  for (const p of app.tabs) await shown(p, 'Review visit')
  const edit = (action, installation = 0, charger_id) => app.sdk.executeGame(app.company, {
    network_id: 'refit', site: 24, installation, charger_id, action,
  })
  const tile = app.frame.sites[0].outlets[0].pad
  assert.equal(edit({ kind: 'build', tool: 'Sell', tile, kit: { finish: 0, swivel: false } }).status, 'applied')
  const updated = (await app.advance()).sites[0]
  assert.equal(updated.installation, 1)
  assert.equal(updated.outlets.length, 1)
  assert.deepEqual(updated.outlets[0].contact, first.contact)
  for (const p of app.tabs) {
    await tap(p, 'Review visit')
    await paint(p)
    assert.match((await state(p)).inspector?.Meter ?? '', /first/)
  }
  await shown(b, 'Admit visit', false)
  assert.deepEqual(app.writes, [])
  const old = await app.command(a, 'Admit visit', 'pending', { defer: true })
  assert.equal(old.command.action.input.outlet, 0)
  assert.deepEqual(old.command.charger_id, first.charger_id)
  const serving = (await app.advance(30)).sites[0].outlets[0]
  assert.ok(serving.charging)
  const limit = { kind: 'session_constraint', session: serving.contact.session,
    source: 'fleet', kw: 22, until: null }
  assert.equal(app.sdk.operate(app.company, limit).status, 'applied')
  const capped = (await app.advance(30)).sites[0].outlets[0]
  assert.equal(capped.kw, 22)
  for (const p of app.tabs) assert.match((await state(p)).inspector.Meter, /External cap 22 kW/)
  assert.equal(edit({ kind: 'operate', input: {
    kind: 'stop', outlet: 0, attempt: serving.attempt,
  } }, 1, serving.charger_id).status, 'pending')
  while (app.frame.tick < 3500 && !app.frame.sites[0].outlets[0].awaiting_admission) app.step(30)
  const next = (await app.advance()).sites[0].outlets[0]
  assert.equal(next.contact.visit, 'next')
  assert.equal(next.receipts, 1)
  assert.equal(app.sdk.operate(app.company, limit).status, 'rejected')
  assert.equal(app.sdk.operate(app.company, { ...limit, kw: null }).status, 'rejected')
  assert.deepEqual(next.constraints ?? {}, {})
  await old.deliver()
  for (const p of app.tabs) {
    const current = await state(p)
    assert.match(current.inspector.Meter, /next/)
    assert.match(current.inspector.Meter, /Uncapped/)
    assert.equal(current.inspector.Status, 'Awaiting admission')
    assert.doesNotMatch(current.feedback ?? '', /Charging started/)
    assert.equal(current.activity.filter(x => x.detail.startsWith('Session 1 started')).length, 1)
  }
  assert.equal(app.sdk.executeGame(app.company, old.command).status, 'rejected')
  assert.equal(app.writes.length, 1)
  app.check()
})
