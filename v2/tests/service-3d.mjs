import assert from 'node:assert/strict'
import { test } from 'node:test'
import { deflateSync, inflateSync } from 'node:zlib'
import { handoff, serviceHost } from './installed-company.mjs'
import { button, key, mesa, shown, state, tap } from './game-page.mjs'
import { CCS1_BUS } from './company-page.mjs'

test('a trapped driver can be watched and helped across handoff and recovery', {
  timeout: mesa ? 900_000 : 360_000,
}, async t => {
  const app = await serviceHost(t, 'jam')
  const outlet = 1
  const charger = app.sdk.readEquipment(app.company)[outlet].id
  app.sdk.configureScenario(app.company, {
    arrivals: [{
      location: 1, tick: 1, visit: 'trapped', energy_kwh: 0.25,
      patience: 'high', ...CCS1_BUS,
    }],
    faults: [{ tick: 720, charger, fault: 'stuck_connector' }],
    technician: { available_from: 1, available_until: 9000, travel_ticks: 150, repair_ticks: 600 },
  })
  let frame = app.step(30)
  while (frame.tick < 960) frame = app.step(30)
  const site = () => frame.sites[0]
  const incident = site().incidents[outlet]
  assert.equal(site().visits.trapped.stage, 'stuck')
  assert.equal(site().visits.trapped.outlet, outlet)
  const before = frame.cash_cents
  const postings = frame.postings
  const a = await app.join()
  const b = await app.join()
  const { tabs } = app
  const call = 'Call tech   $150/h'
  const help = 'Send Ant  ·  Free   [H]'
  const execute = command => app.sdk.executeGame(app.company, command)
  async function publish(tick) {
    frame = await app.advance(tick - frame.tick)
  }
  for (const p of tabs) {
    await shown(p, 'Watch')
    await shown(p, call, p === a)
    await shown(p, help, p === a)
  }
  await tap(b, 'Watch')
  await shown(b, 'Watch', false)
  await shown(b, 'Follow', false)
  await shown(a, 'Watch')
  await key(b, 'h')
  assert.deepEqual(app.writes, [], 'observation stays local')

  // Drop the first controller's help request before the host sees it.
  // Keep polling to allow a real handoff. After booking we can challenge
  // the station directly with the original competing repair.
  let release
  const hold = route => {
    const { batch, ...poll } = route.request().postDataJSON()
    const command = batch?.requests[0].intent.command
    if (!command) return route.continue()
    release = command
    return route.continue({ postData: JSON.stringify(poll) })
  }
  await a.route('**/poll', hold)
  await Promise.all([
    a.waitForResponse(r => release && r.url() === app.origin + '/poll'),
    button(a, help),
  ])
  await a.unroute('**/poll', hold)
  assert.deepEqual(release.charger_id, charger)
  assert.deepEqual(release.action, { kind: 'hero', order: { order: 'repair', outlet, incident, price: 0 } })
  await handoff(a, b)
  await shown(a, call, false)
  await shown(a, help, false)
  await shown(b, call)
  const { command } = await app.command(b, call, 'pending')
  assert.deepEqual(command.charger_id, charger)
  assert.deepEqual(command.action, { kind: 'dispatch', outlet, incident })
  assert.equal(execute(release).reason, 'technician already assigned')
  assert.equal(execute(command).reason, 'incident already assigned')
  await publish(990)
  for (const p of tabs) {
    await shown(p, call, false)
    await shown(p, help, false)
  }
  await publish(1530)
  assert.equal(site().technician.state, 'Repairing')
  app.restart()
  await publish(2100)
  assert.equal(site().outlets[outlet].jammed, false)
  assert.equal(site().incidents[outlet], null)
  await publish(3060)
  assert.equal(site().visits.trapped, undefined)
  const jobs = Object.values(frame.calendar.orders)
  assert.equal(jobs.length, 1)
  assert.equal(jobs[0].status, 'Resolved')
  assert.equal(jobs[0].attempt, 1)
  assert.equal(jobs[0].invoice_cents, Math.round(25 * 15000 / 3600))
  const events = frame.company.activity.map(a => a.event)
  assert.equal(events.filter(e => e.Station?.fault_cleared?.fault === 'stuck_connector').length, 1)
  assert.equal(events.filter(e => e.IdleFee).length, 0, 'the driver could not unplug')
  assert.equal(frame.cash_cents, before - jobs[0].invoice_cents)
  assert.equal(frame.postings, postings + 1)
  assert.equal(execute(command).status, 'rejected')
  assert.equal(execute(release).status, 'rejected')
  await publish(3090)
  assert.equal(frame.postings, postings + 1)
  for (const p of tabs) {
    await shown(p, 'Watch', false)
    await shown(p, call, false)
    await shown(p, 'Follow')
    const view = await state(p)
    assert.equal(view.activity.filter(n => n.detail === 'Repair complete').length, 1)
  }
  assert.equal(app.writes.length, 1)
  app.check()
})

async function inspectorReads(pages, field, text) {
  await Promise.all(pages.map(page => page.waitForFunction(({ field, text }) =>
    window.__kwtycoon_bridge?.inspector?.[field]?.includes(text), { field, text })))
}

test('power modules cool before reset while O&M reboots a neighbor and paid work survives restore', {
  timeout: mesa ? 1_200_000 : 420_000,
}, async t => {
  const app = await serviceHost(t, 'modules')
  const [first, second] = app.sdk.readEquipment(app.company).map(e => e.id)
  app.sdk.configureScenario(app.company, {
    faults: [{ tick: 1, charger: second, fault: 'firmware_fault' }],
    technician: { available_from: 1, available_until: 50000, travel_ticks: 30, repair_ticks: 300 },
  })
  app.step()
  app.arrange({ kind: 'upgrade', id: 'OemDetect' })
  // Start with used hardware. Once a player joins, the engine owns the heat,
  // wear and state of the installation through every action and restore.
  const data = JSON.parse(inflateSync(Buffer.from(app.company.checkpoint(), 'base64')))
  const [hot, dirty] = data.sites[0].station.units.map(u => u.charger.rack)
  Object.assign(hot.modules[0], { tripped: true, heat: 1, limited: true })
  hot.revision++
  dirty.modules[1].wear = 0.85
  dirty.filter.zones = [0.88, 0.87, 0.89]
  app.loadFixture(deflateSync(JSON.stringify(data)).toString('base64'))
  let frame = app.step(30 - app.frame.tick)
  const site = () => frame.sites[0]
  const property = () => site().property
  const execute = command => app.sdk.executeGame(app.company, command)
  const before = frame.cash_cents
  const a = await app.join()
  const b = await app.join()
  const service = 'Dispatch technician'
  const reading = (field, text) => inspectorReads(app.tabs, field, text)
  async function publish(tick) {
    frame = await app.advance(tick - frame.tick)
  }
  for (const p of app.tabs) await app.inspect(p, site().outlets[0].pad, p === b)
  await reading('Guidance', 'Reduced power · 92.0 of 138.0 kW')
  await reading('Guidance', 'Cooling before reset.')
  assert.equal(property().rack_offers[0], null)
  for (const p of app.tabs) await shown(p, service, false)
  await publish(630)
  assert.equal(property().cabinets[1].restart.automatic, true)
  assert.equal(site().outlets[1].isolated, true)
  app.restart()
  await publish(1380)
  const reset = property().rack_offers[0]
  assert.deepEqual(reset, { work: 'reset', revision: hot.revision, max_cents: 0 })
  await reading('Service', 'Reset modules · Free')
  await button(b, service)
  assert.equal(app.writes.length, 0, 'observer cannot reset modules')
  const { command } = await app.command(a, service)
  assert.deepEqual(command.charger_id, first)
  assert.deepEqual(command.action, { kind: 'service_rack', outlet: 0, offer: reset })
  assert.equal(execute(command).status, 'rejected')
  await publish(1410)
  await reading('Guidance', 'Reduced power · 115.0 of 138.0 kW')
  await reading('Guidance', 'Cooling under load.')
  await publish(3580)
  assert.equal(property().cabinets[0].rack.modules[0].limited, false)
  for (const p of app.tabs) {
    assert.doesNotMatch((await state(p)).inspector.Guidance, /Reduced power/)
    await button(p, 'Close inspector')
    await app.inspect(p, site().outlets[1].pad, p === b)
  }
  await reading('Status', 'Restarting...')
  await publish(6000)
  assert.equal(site().outlets[1].active_fault, null)
  assert.equal(site().outlets[1].isolated, false)
  const auto = frame.company.activity.filter(a => a.event.Station?.fault_cleared?.automatic)
  assert.equal(auto.length, 1)
  assert.deepEqual(auto[0].event.Station.fault_cleared.charger, second)
  assert.equal(frame.cash_cents, before)
  await reading('Guidance', 'Reduced power')
  for (const [work, label, cents] of [
    ['clean_filter', 'Clean filter', 7504],
    ['service_modules', 'Service modules', 44042],
  ]) {
    const offer = property().rack_offers[1]
    assert.equal(offer.work, work)
    await reading('Service', label + ' · $' + Math.ceil(offer.max_cents / 100) + ' max')
    const cash = frame.cash_cents
    const postings = frame.postings
    const { command } = await app.command(a, service, 'pending')
    assert.deepEqual(command.charger_id, second)
    assert.deepEqual(command.action, { kind: 'service_rack', outlet: 1, offer })
    assert.equal(execute(command).status, 'rejected')
    await publish(frame.tick + 60)
    const job = Object.values(frame.calendar.orders).find(job => job.status === 'OnSite')
    assert.ok(job)
    assert.equal(property().rack_offers[1], null)
    assert.equal(frame.postings, postings)
    app.restart()
    await publish(frame.tick + 2100)
    const complete = frame.calendar.orders[job.id]
    assert.equal(complete.status, 'Resolved')
    assert.equal(complete.invoice_cents, cents)
    assert.ok(cents <= offer.max_cents)
    assert.equal(frame.cash_cents, cash - cents)
    assert.equal(frame.postings, postings + 1)
    await reading('Meter', 'Job ' + job.incident + ' · Complete · $' + (cents / 100).toFixed(2))
    assert.equal(execute(command).status, 'rejected')
  }
  const rack = property().cabinets[1].rack
  assert.deepEqual(rack.filter.zones, [0, 0, 0])
  assert.equal(rack.modules[1].wear, 0)
  assert.equal(property().rack_offers[1], null)
  assert.equal(app.writes.length, 3)
  app.check()
})

test('a failed visit waits for Send again after restore and bills labor only once on return', {
  timeout: mesa ? 900_000 : 360_000,
}, async t => {
  // The normal technician fails this first visit. A scripted technician
  // always succeeds and would bypass the behavior under test.
  const app = await serviceHost(t, 'retry', 6)
  const charger = app.sdk.readEquipment(app.company)[0].id
  app.sdk.configureScenario(app.company, { faults: [{ tick: 1, charger, fault: 'ground_fault' }] })
  app.step(30)
  for (const id of ['OemDetect', 'OemOptimize']) app.arrange({ kind: 'upgrade', id })
  let frame = app.step(30)
  const job = () => Object.values(frame.calendar.orders)[0]
  const site = () => frame.sites[0]
  const before = frame.cash_cents
  while (frame.tick < 75000 && job().status !== 'NeedsRetry') frame = app.step(30)
  assert.equal(job().status, 'NeedsRetry')
  assert.equal(job().attempt, 1)
  assert.equal(job().invoice_cents, 29469)
  assert.equal(frame.cash_cents, before - job().invoice_cents)
  const cash = frame.cash_cents
  const postings = frame.postings
  app.restart()
  frame = await app.advance(120)
  const [visit] = site().property.return_visits
  assert.deepEqual(visit, { incident: job().incident, revision: job().revision, estimated_cents: 1969 })
  assert.deepEqual(site().property.prepaid_parts, [visit.incident])
  const a = await app.join()
  const b = await app.join()
  for (const p of app.tabs) await app.inspect(p, site().outlets[0].pad, p === b)
  await inspectorReads(app.tabs, 'Service', 'Send again')
  await inspectorReads(app.tabs, 'Guidance', '$19.69 for labor. Parts already paid.')
  await button(b, 'Dispatch technician')
  assert.equal(app.writes.length, 0, 'observer cannot approve a return visit')
  const execute = command => app.sdk.executeGame(app.company, command)
  const stale = { ...visit, revision: visit.revision - 1 }
  assert.equal(execute({
    network_id: 'retry', site: 1, installation: 0, charger_id: charger,
    action: { kind: 'retry', outlet: 0, visit: stale },
  }).status, 'rejected')
  const { command } = await app.command(a, 'Dispatch technician', 'pending')
  assert.deepEqual(command.charger_id, charger)
  assert.deepEqual(command.action, { kind: 'retry', outlet: 0, visit })
  assert.equal(execute(command).status, 'rejected')
  frame = await app.advance(600)
  assert.equal(job().attempt, 2)
  assert.equal(frame.cash_cents, cash)
  assert.deepEqual(site().property.return_visits, [])
  app.restart()
  frame = await app.advance(16000)
  assert.equal(Object.keys(frame.calendar.orders).length, 1)
  assert.equal(job().status, 'Resolved')
  assert.equal(job().attempt, 2)
  assert.equal(job().invoice_cents, visit.estimated_cents)
  assert.equal(frame.cash_cents, cash - visit.estimated_cents)
  assert.equal(frame.postings, postings + 1)
  assert.equal(site().outlets[0].active_fault, null)
  await inspectorReads(app.tabs, 'Meter', 'Complete · $19.69')
  assert.equal(execute(command).status, 'rejected')
  assert.equal(app.writes.length, 1)
  app.check()
})
