// Verify a repair from the charger inspector all the way to the host ledger.
// The observer joins again during paid work in a completely new game tab.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { deflateSync, inflateSync } from 'node:zlib'
import { installedCompany } from './installed-company.mjs'
import { button, capture, click, feedback, key, mesa, paint, shown, state, tap } from './game-page.mjs'
import { CCS1_BUS, observe } from './company-page.mjs'

function serviceHost(t, networkId, seed = 42) {
  return installedCompany(t, {
    networkId, nowMs: Date.parse('2027-05-02T12:00:00Z'),
    viewport: { width: 1600, height: 900 },
    sites: [{ site: 1, layout: 'Express', seed, supervised: false, random_faults: false,
      utc_offset_seconds: 0, arrivals_until: 0 }],
  })
}

async function handoff(a, b) {
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(a, 'Network control')
  await shown(b, 'Release control')
}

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

test('reboots follow the current fault and a returning observer sees one repair bill', {
  timeout: mesa ? 1_500_000 : 480_000,
}, async t => {
  const sites = [1, 2].map(site => ({
    site, layout: 'Express', seed: 42, supervised: false, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }))
  const network = 'service'
  const app = await installedCompany(t, {
    networkId: network, sites, nowMs: Date.parse('2027-05-02T12:00:00Z'), viewport: { width: 1600, height: 900 },
  })
  const equipment = app.sdk.readEquipment(app.company)
  const at = (site, serial) => equipment.find(c => c.id.location === site && c.id.serial === serial).id
  const soft = 60 * app.sdk.TICK_HZ
  const hard = 180 * app.sdk.TICK_HZ
  const second = 30 + soft + 30
  const firmware = second + soft + 30
  const repaired = firmware + hard
  const remote = at(1, 2)
  const physical = at(2, 1)
  app.sdk.configureScenario(app.company, {
    arrivals: [{
      location: 1, tick: repaired + 600, visit: 'after', energy_kwh: 2,
      patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
    }],
    faults: [
      { tick: 1, charger: remote, fault: 'communication_error' },
      { tick: 1, charger: physical, fault: 'ground_fault' },
      { tick: second, charger: remote, fault: 'communication_error' },
      { tick: firmware, charger: remote, fault: 'firmware_fault' },
    ],
    technician: { available_from: 1, available_until: repaired + 9000, travel_ticks: 150, repair_ticks: 600 },
  })
  const execute = cmd => app.sdk.executeGame(app.company, cmd)
  // Only the second site's monitoring contract detects the ground fault.
  assert.equal(execute({
    network_id: network, site: 2, installation: 0, action: { kind: 'upgrade', id: 'OemDetect' },
  }).status, 'applied')
  const step = () => app.step(30)
  let frame = step()
  const a = await app.join()
  let b = await app.join()
  const { tabs } = app
  let site = 0
  const outlet = () => frame.sites[site].outlets[1 - site]
  const cabinet = () => frame.sites[0].property.cabinets[1]
  const job = () => {
    const orders = Object.values(frame.calendar.orders)
    assert.equal(orders.length, 1)
    assert.deepEqual(orders[0].charger_id, physical)
    return orders[0]
  }
  async function publish(tick) {
    while (app.frame.tick < tick) step()
    frame = app.frame
    assert.equal(frame.tick, tick)
    for (const p of tabs) await observe(p, frame, site)
  }
  async function select(p) {
    await app.visit(p, site)
    await app.inspect(p, outlet().pad, p === b)
  }
  async function reading(field, text) {
    for (const p of tabs) {
      await p.waitForFunction(({ field, text }) =>
        window.__kwtycoon_bridge?.inspector?.[field]?.includes(text), { field, text })
    }
  }
  async function disabled(p, name) {
    const before = app.writes.length
    await button(p, name)
    assert.equal(app.writes.length, before)
  }
  async function reboot(before) {
    const status = before ? 'rejected' : 'applied'
    const { command, outcome } = await app.command(a, 'Reboot charger', status, { before })
    assert.deepEqual(command.charger_id, remote)
    assert.deepEqual(command.action, { kind: 'reboot', outlet: 1, fault_revision: outlet().fault_revision })
    await feedback(a, before ? outcome.reason : 'Reboot')
    return command
  }

  for (const p of tabs) await select(p)
  await reading('Guidance', 'Soft reboot to restore service')
  await disabled(b, 'Reboot charger')
  const first = await reboot()
  await publish(60)
  assert.equal(outlet().isolated, true)
  assert.equal(cabinet().restart.remaining_secs, 59)
  await reading('Status', 'Restarting... 59 s')
  await disabled(a, 'Reboot charger')
  app.restart()
  await publish(soft)
  await reading('Status', 'Restarting... 1 s')
  await publish(30 + soft)
  assert.equal(outlet().active_fault, null)
  assert.equal(outlet().isolated, false)
  await publish(second)
  assert.equal(execute(first).reason, 'fault changed')
  await reading('Guidance', 'Soft reboot to restore service')
  // An authorized host client resolves the fault while the request is
  // in flight. A stale reboot cannot clear a different fault revision.
  let race
  await reboot(command => {
    race = execute(command)
    while (app.frame.tick < firmware) step()
  })
  assert.equal(race.status, 'applied')
  await publish(firmware)
  assert.equal(app.writes.at(-1).outcome.reason, 'fault changed')
  assert.ok(!(await state(b)).feedback?.includes('fault changed'))
  assert.equal(outlet().active_fault, 'firmware_fault')
  await reading('Guidance', 'Hard reboot to restore service')
  await reboot()
  await publish(firmware + 30)
  assert.equal(outlet().isolated, true)
  await reading('Status', 'Restarting... 179 s')
  await publish(repaired - 30)
  await reading('Status', 'Restarting... 1 s')
  await publish(repaired)
  assert.equal(outlet().active_fault, null)
  assert.equal(outlet().isolated, false)

  site = 1
  for (const p of tabs) {
    await button(p, 'Close inspector')
    await select(p)
  }
  assert.ok(outlet().fault_reported)
  // Offering the cart must leave the diagnosis visible in both tabs.
  await reading('Guidance', 'Ground Fault.')
  await reading('Guidance', 'Bring cart')
  await capture(a, 'controller', 'ground-fault')
  await capture(b, 'observer', 'ground-fault')
  const before = frame.cash_cents
  const postings = frame.postings
  const incident = frame.sites[1].incidents[0]
  const title = 'Job ' + incident + ' · '
  await disabled(b, 'Dispatch technician')
  const { command } = await app.command(a, 'Dispatch technician', 'pending')
  assert.deepEqual(command.charger_id, physical)
  assert.deepEqual(command.action, { kind: 'dispatch', outlet: 0, incident })
  assert.equal(execute(command).reason, 'incident already assigned')
  await feedback(a, 'Service requested')
  await publish(repaired + 30)
  assert.equal(job().status, 'Travelling')
  await reading('Meter', title + 'En route')
  await disabled(a, 'Dispatch technician')
  await publish(repaired + 600)
  assert.equal(job().status, 'OnSite')
  assert.equal(frame.sites[1].technician.state, 'Repairing')
  const remaining = () => Math.ceil(frame.sites[1].technician.remaining)
  const start = remaining()
  assert.ok(start > 0 && start < 20)
  assert.equal(frame.postings, postings)
  app.restart()
  await b.close()
  b = await app.join()
  await select(b)
  await reading('Meter', title + 'Repairing · ' + start + ' s left')
  await publish(repaired + 750)
  assert.ok(remaining() < start)
  await reading('Meter', title + 'Repairing · ' + remaining() + ' s left')
  assert.equal(execute(command).reason, 'incident already assigned')
  await publish(repaired + 1890)
  await feedback(a, 'Repair complete')
  assert.equal(job().status, 'Resolved')
  assert.equal(job().attempt, 1)
  assert.equal(outlet().active_fault, null)
  // $200 in parts plus 5 s travel and 20 s work at $150 per hour.
  const charge = 20000 + Math.round(25 * 15000 / 3600)
  assert.equal(job().invoice_cents, charge)
  assert.equal(frame.cash_cents, before - charge)
  assert.equal(frame.postings, postings + 1)
  await reading('Meter', title + 'Complete · $' + (charge / 100).toFixed(2))
  assert.equal(execute(command).status, 'rejected')
  await publish(repaired + 1950)
  assert.equal(frame.postings, postings + 1)
  assert.equal(frame.cash_cents, before - charge)
  site = 0
  assert.equal(outlet().contact.visit, 'after')
  assert.ok(outlet().charging && outlet().kw > 0 && outlet().wh > 0)
  for (const p of tabs) {
    await button(p, 'Close inspector')
    await select(p)
  }
  await reading('Meter', 'after')
  await reading('Driver', 'Sedan')
  assert.equal(app.writes.length, 4)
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

test('Hero view steers on keys and pointer and stops after control changes', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await serviceHost(t, 'walk')
  app.step(30)
  const a = await app.join()
  const b = await app.join()
  const hero = () => app.frame.sites[0].property.hero
  async function stride(run, trigger) {
    const before = app.writes.length
    const { command } = await app.command(a, trigger)
    assert.equal(app.writes.length, before + 1, 'one stride per displayed tick')
    assert.equal(command.site, 1)
    assert.equal(command.action.kind, 'hero')
    const order = command.action.order
    assert.equal(order.order, 'stride')
    assert.equal(order.run, run)
    assert.ok(Math.abs(Math.hypot(...order.direction) - 1) < 1e-5)
    return order.direction
  }
  // O must work even if the operator model is still loading.
  await key(a, 'o')
  await shown(a, 'Back to map')
  assert.deepEqual(app.writes, [], 'changing camera is local')
  const walk = await stride(false, () => a.keyboard.down('w'))
  await a.keyboard.down('Shift')
  const run = await stride(true, () => app.advance())
  const walked = hero().metres
  assert.ok(walked > 0 && !hero().running)
  assert.ok(walk[0] * run[0] + walk[1] * run[1] > 0.99)
  await a.keyboard.up('w')
  await a.keyboard.up('Shift')
  await paint(a)
  await app.advance(3)
  assert.ok(hero().running && hero().metres > 4 * walked)

  // A right drag must only steer, even when the cursor crosses the lot.
  await a.mouse.move(800, 450)
  await a.mouse.down({ button: 'right' })
  await paint(a)
  assert.equal(app.writes.length, 2, 'a neutral hold must not cancel a job')
  await stride(true, () => a.mouse.move(1070, 430))
  await a.mouse.up({ button: 'right' })
  await paint(a)
  await app.advance(2)
  assert.ok(hero().running)
  await handoff(a, b)
  app.restart()
  await app.advance(2)
  const stopped = hero().position
  assert.ok(!hero().running && !hero().goal && !hero().charger_id)
  await key(a, 'w')
  await app.advance(30)
  assert.deepEqual(hero().position, stopped)
  assert.equal(app.writes.length, 3, 'observer cannot steer or assign a cabinet')
  app.check()
})

test('one drag parks the parts cart and a second restocks it after a field repair', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await serviceHost(t, 'cart')
  const charger = app.sdk.readEquipment(app.company)[0].id
  app.sdk.configureScenario(app.company, { faults: [{ tick: 1, charger, fault: 'ground_fault' }] })
  app.step()
  app.arrange({ kind: 'upgrade', id: 'OemDetect' })
  const publish = seconds => app.advance(seconds * app.sdk.TICK_HZ)
  await publish(15)
  const site = () => app.frame.sites[0]
  const pad = site().outlets[0].pad
  const before = app.frame.cash_cents
  const a = await app.join()
  const b = await app.join()
  async function drag(target) {
    const count = app.writes.length
    await a.waitForFunction(() => !!window.__kwtycoon_bridge.elements.PartsCart)
    const { elements } = await state(a)
    const move = async box => {
      await a.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
      await paint(a)
    }
    await move(elements.PartsCart)
    await a.mouse.down()
    await paint(a)
    await move(target ? elements[target] : { x: 1400, y: 190, width: 1, height: 1 })
    assert.equal(app.writes.length, count, 'holding above a target does not authorize a move')
    await a.mouse.up()
    await paint(a)
    await shown(a, 'Close inspector', false)
  }
  async function apply(trigger, order) {
    const { command } = await app.command(a, trigger)
    assert.equal(command.action.kind, 'hero')
    assert.equal(command.action.order.order, order)
    if (order !== 'restock') assert.deepEqual(command.charger_id, charger)
  }
  await button(a, 'Hero')
  await drag(null)
  await drag('PartsLocker')
  assert.deepEqual(app.writes, [], 'a miss or a full cart cannot start a move')
  await apply(() => drag('Cabinet_' + pad.join('_')), 'cart')
  await publish(2)
  app.restart()
  await publish(48)
  assert.deepEqual(site().property.cart.stop, { Bay: pad })
  assert.equal(app.frame.cash_cents, before)
  await app.inspect(b, pad, true)
  await tap(b, 'Send hero')
  await feedback(b, 'View only')
  await key(b, 'h')
  await app.inspect(a, pad)
  assert.equal(app.writes.length, 1, 'neither observer input assigned a repair')
  await apply('Send hero', 'repair')
  await button(a, 'Close inspector')
  await publish(50)
  assert.equal(site().outlets[0].active_fault, null)
  assert.deepEqual(site().property.cart.stock, [true, true, true, false])
  assert.equal(app.frame.cash_cents, before - 20_000)
  assert.equal((await state(b)).inspector.Status, 'Available')
  await button(a, 'Hero')
  await apply(() => drag('PartsLocker'), 'restock')
  await publish(50)
  assert.equal(site().property.cart.stop, 'Locker')
  assert.ok(site().property.cart.stock.every(Boolean))
  assert.equal(app.frame.cash_cents, before - 20_000)
  assert.equal(app.writes.length, 3)
  app.check()
})
