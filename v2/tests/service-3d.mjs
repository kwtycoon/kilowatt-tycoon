// Verify a repair from the charger inspector all the way to the host ledger.
// The observer joins again during paid work in a completely new game tab.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { installedCompany } from './installed-company.mjs'
import { button, capture, click, feedback, key, mesa, paint, shown, state, tap } from './game-page.mjs'
import { observe } from './company-page.mjs'

function serviceHost(t, networkId) {
  return installedCompany(t, {
    networkId, nowMs: Date.parse('2027-05-02T12:00:00Z'),
    viewport: { width: 1600, height: 900 },
    sites: [{ site: 1, layout: 'Express', seed: 42, supervised: false, random_faults: false,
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
      patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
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
  const idle = events.filter(e => e.IdleFee)
  assert.equal(idle.length, 1)
  assert.equal(frame.cash_cents, before + Math.round(100 * idle[0].IdleFee.fee) - jobs[0].invoice_cents)
  assert.equal(frame.postings, postings + 2)
  assert.equal(execute(command).status, 'rejected')
  assert.equal(execute(release).status, 'rejected')
  await publish(3090)
  assert.equal(frame.postings, postings + 2)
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
  const remote = at(1, 2)
  const physical = at(2, 1)
  app.sdk.configureScenario(app.company, {
    arrivals: [{
      location: 1, tick: 2100, visit: 'after', energy_kwh: 2,
      patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
    }],
    faults: [
      { tick: 1, charger: remote, fault: 'communication_error' },
      { tick: 1, charger: physical, fault: 'ground_fault' },
      { tick: 330, charger: remote, fault: 'communication_error' },
      { tick: 1440, charger: remote, fault: 'firmware_fault' },
    ],
    technician: { available_from: 1, available_until: 9000, travel_ticks: 150, repair_ticks: 600 },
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
  assert.equal(outlet().active_fault, null)
  assert.ok(cabinet().cooldowns.SoftReboot > 0)
  await publish(330)
  await reading('Guidance', 'Soft reboot available in')
  await disabled(a, 'Reboot charger')
  assert.equal(execute(first).reason, 'fault changed')
  await publish(1320)
  await reading('Guidance', 'Soft reboot to restore service')
  // An authorized host client resolves the fault while the request is
  // in flight. A stale reboot cannot clear a different fault revision.
  let race
  await reboot(command => {
    race = execute(command)
    while (app.frame.tick < 1440) step()
  })
  assert.equal(race.status, 'applied')
  await publish(1440)
  assert.equal(app.writes.at(-1).outcome.reason, 'fault changed')
  assert.ok(!(await state(b)).feedback?.includes('fault changed'))
  assert.equal(outlet().active_fault, 'firmware_fault')
  await reading('Guidance', 'Hard reboot to restore service')
  await reboot()
  await publish(1500)
  assert.equal(outlet().active_fault, null)
  assert.ok(cabinet().cooldowns.HardReboot > 110)
  assert.ok(cabinet().cooldowns.SoftReboot > 0)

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
  await publish(1530)
  assert.equal(job().status, 'Travelling')
  await reading('Meter', title + 'En route')
  await disabled(a, 'Dispatch technician')
  await publish(2100)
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
  await publish(2250)
  assert.ok(remaining() < start)
  await reading('Meter', title + 'Repairing · ' + remaining() + ' s left')
  assert.equal(execute(command).reason, 'incident already assigned')
  await publish(3390)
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
  await publish(3450)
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
