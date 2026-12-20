// Verify a repair from the charger inspector all the way to the host ledger.
// The observer joins again during paid work in a completely new game tab.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, click, feedback, key, mesa, paint, shown, state, tap } from './game-page.mjs'
import {
  companyLoader, gameTabs, grant, inspectCabinet, observe, reply, request, send, take, withEvents,
} from './company-page.mjs'

test('a trapped driver can be watched and helped across handoff and recovery', {
  timeout: mesa ? 900_000 : 360_000,
}, async t => {
  const fresh = companyLoader(t)
  const network = 'jam'
  let host = (await fresh()).live(network, Date.parse('2027-05-02T12:00:00Z'), JSON.stringify([{
    site: 1, layout: 'Express', seed: 42, supervised: false, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }]))
  t.after(() => host.free())
  const outlet = 1
  const charger = JSON.parse(host.equipment())[outlet].id
  host.configure_scenario(JSON.stringify({
    arrivals: [{
      location: 1, tick: 1, visit: 'trapped', energy_kwh: 0.25,
      patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
    }],
    faults: [{ tick: 720, charger, fault: 'stuck_connector' }],
    technician: { available_from: 1, available_until: 9000, travel_ticks: 150, repair_ticks: 600 },
  }))
  const step = () => JSON.parse(host.advance(30))
  let frame = step()
  while (frame.tick < 960) frame = step()
  const site = () => frame.sites[0]
  const incident = site().incidents[outlet]
  assert.equal(site().visits.trapped.stage, 'stuck')
  assert.equal(site().visits.trapped.outlet, outlet)
  const before = frame.cash_cents
  const postings = frame.postings
  const { a, b, tabs, errors } = await gameTabs(t, frame)
  const call = 'Call tech   $150/h'
  const help = 'Send Ant  ·  Free   [H]'
  const execute = command => JSON.parse(host.execute(JSON.stringify(command)))
  async function publish(tick) {
    let next = frame
    while (next.tick < tick) next = step()
    frame = withEvents(host, frame, next)
    for (const p of tabs) {
      await send(p, frame)
      await observe(p, frame)
    }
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
  assert.equal(await take(b), null, 'observation stays local')

  // Hold the former controller's request in transit until the technician
  // is booked. Both controls must name the same physical repair ticket.
  const release = (await request(a, help, 1)).intent.command
  assert.deepEqual(release.charger_id, charger)
  assert.deepEqual(release.action, { kind: 'hero', order: { order: 'repair', outlet, incident, price: 0 } })
  await grant(a, 2, 'B', false)
  await grant(b, 2, 'B', true)
  await shown(a, call, false)
  await shown(a, help, false)
  await shown(b, call)
  const { id, intent: { command } } = await request(b, call, 2)
  assert.deepEqual(command.charger_id, charger)
  assert.deepEqual(command.action, { kind: 'dispatch', outlet, incident })
  const pending = execute(command)
  assert.equal(pending.status, 'pending')
  assert.equal(execute(release).reason, 'technician already assigned')
  assert.equal(execute(command).reason, 'incident already assigned')
  await reply(b, id, pending)
  await publish(990)
  for (const p of tabs) {
    await shown(p, call, false)
    await shown(p, help, false)
  }
  await publish(1530)
  assert.equal(site().technician.state, 'Repairing')
  const restored = (await fresh()).restore(host.checkpoint())
  host.free()
  host = restored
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
    assert.equal(await take(p), null)
  }
  assert.deepEqual(errors, [])
})

test('reboots follow the current fault and a returning observer sees one repair bill', {
  timeout: mesa ? 1_500_000 : 480_000,
}, async t => {
  const freshGuest = companyLoader(t)
  const sites = [1, 2].map(site => ({
    site, layout: 'Express', seed: 42, supervised: false, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }))
  const network = 'service'
  let host = (await freshGuest()).live(network, Date.parse('2027-05-02T12:00:00Z'), JSON.stringify(sites))
  t.after(() => host.free())
  const equipment = JSON.parse(host.equipment())
  const at = (site, serial) => equipment.find(c => c.id.location === site && c.id.serial === serial).id
  const remote = at(1, 2)
  const physical = at(2, 1)
  host.configure_scenario(JSON.stringify({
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
  }))
  const execute = cmd => JSON.parse(host.execute(JSON.stringify(cmd)))
  // Only the second site's monitoring contract detects the ground fault.
  assert.equal(execute({
    network_id: network, site: 2, installation: 0, action: { kind: 'upgrade', id: 'OemDetect' },
  }).status, 'applied')
  const step = () => JSON.parse(host.advance(30))
  let frame = step()
  const { a, tabs, errors, open } = await gameTabs(t, frame)
  let b = tabs[1]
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
    let next = frame
    while (next.tick < tick) next = step()
    assert.equal(next.tick, tick)
    frame = withEvents(host, frame, next)
    for (const p of tabs) {
      await send(p, frame)
      await observe(p, frame, site)
    }
  }
  async function select(p) {
    if ((await state(p)).viewed_site_id !== site + 1) {
      await button(p, 'Choose station')
      await click(p, 'VisitSite_' + (site + 1))
      await observe(p, frame, site)
    }
    await inspectCabinet(p, outlet().pad)
  }
  async function reading(field, text) {
    for (const p of tabs) {
      await p.waitForFunction(({ field, text }) =>
        window.__kwtycoon_bridge?.inspector?.[field]?.includes(text), { field, text })
    }
  }
  async function disabled(p, name) {
    await button(p, name)
    assert.equal(await take(p), null)
  }
  async function reboot() {
    const { id, intent: { command } } = await request(a, 'Reboot charger', 1)
    assert.deepEqual(command.charger_id, remote)
    assert.deepEqual(command.action, { kind: 'reboot', outlet: 1, fault_revision: outlet().fault_revision })
    return { id, command }
  }
  async function applied({ id, command }) {
    const result = execute(command)
    assert.equal(result.status, 'applied', result.reason)
    await reply(a, id, result)
    await feedback(a, 'Reboot')
  }

  for (const p of tabs) await select(p)
  await reading('Guidance', 'Soft reboot to restore service')
  await disabled(b, 'Reboot charger')
  const first = await reboot()
  await applied(first)
  await publish(60)
  assert.equal(outlet().active_fault, null)
  assert.ok(cabinet().cooldowns.SoftReboot > 0)
  await publish(330)
  await reading('Guidance', 'Soft reboot available in')
  await disabled(a, 'Reboot charger')
  assert.equal(execute(first.command).reason, 'fault changed')
  await publish(1320)
  await reading('Guidance', 'Soft reboot to restore service')
  const late = await reboot()
  // Another authorized host client resolves the fault before this intent
  // arrives. Neither its command nor its reply can clear the next incident.
  assert.equal(execute(late.command).status, 'applied')
  await publish(1440)
  const denied = execute(late.command)
  assert.equal(denied.status, 'rejected')
  assert.equal(denied.reason, 'fault changed')
  await reply(a, late.id, denied)
  await feedback(a, denied.reason)
  assert.equal(outlet().active_fault, 'firmware_fault')
  await reading('Guidance', 'Hard reboot to restore service')
  await applied(await reboot())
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
  const before = frame.cash_cents
  const postings = frame.postings
  const incident = frame.sites[1].incidents[0]
  const title = 'Job ' + incident + ' · '
  await disabled(b, 'Dispatch technician')
  const { id, intent: { command } } = await request(a, 'Dispatch technician', 1)
  assert.deepEqual(command.charger_id, physical)
  assert.deepEqual(command.action, { kind: 'dispatch', outlet: 0, incident })
  const pending = execute(command)
  assert.equal(pending.status, 'pending')
  assert.equal(execute(command).reason, 'incident already assigned')
  await reply(a, id, pending)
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
  const saved = host.checkpoint()
  const restored = (await freshGuest()).restore(saved)
  host.free()
  host = restored
  await b.close()
  b = tabs[1] = await open(false, frame)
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
  assert.deepEqual(errors, [])
})

test('Hero view steers on keys and pointer and stops after control changes', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const fresh = companyLoader(t)
  let host = (await fresh()).live('walk', Date.parse('2027-05-02T12:00:00Z'), JSON.stringify([{
    site: 1, layout: 'Express', seed: 42, supervised: false, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }]))
  t.after(() => host.free())
  let frame = JSON.parse(host.advance(30))
  const { a, errors } = await gameTabs(t, frame, { observer: false })
  const hero = () => frame.sites[0].property.hero
  async function advance(ticks) {
    frame = withEvents(host, frame, JSON.parse(host.advance(ticks)))
    await send(a, frame)
    await observe(a, frame)
    await paint(a)
  }
  async function stride(run) {
    const batch = await take(a)
    assert.equal(batch?.revision, 1)
    assert.equal(batch.requests.length, 1, 'a held direction should send once per displayed tick')
    const { command } = batch.requests[0].intent
    assert.equal(command.site, 1)
    assert.equal(command.action.kind, 'hero')
    const order = command.action.order
    assert.equal(order.order, 'stride')
    assert.equal(order.run, run)
    assert.ok(Math.abs(Math.hypot(...order.direction) - 1) < 1e-5)
    assert.equal(JSON.parse(host.execute(JSON.stringify(command))).status, 'applied')
    return order.direction
  }
  // O must work even if the operator model is still loading.
  await key(a, 'o')
  await shown(a, 'Back to map')
  assert.equal(await take(a), null, 'changing camera is local')
  await a.keyboard.down('w')
  await paint(a)
  const walk = await stride(false)
  await a.keyboard.down('Shift')
  await advance(1)
  const walked = hero().metres
  assert.ok(walked > 0 && !hero().running)
  const run = await stride(true)
  assert.ok(walk[0] * run[0] + walk[1] * run[1] > 0.99)
  await a.keyboard.up('w')
  await a.keyboard.up('Shift')
  await advance(3)
  assert.ok(hero().running && hero().metres > 4 * walked)

  // A right drag must only steer, even when the cursor crosses the lot.
  await a.mouse.move(800, 450)
  await a.mouse.down({ button: 'right' })
  await paint(a)
  assert.equal(await take(a), null, 'a neutral hold must not cancel a job')
  await a.mouse.move(1070, 430)
  await paint(a)
  await stride(true)
  await advance(2)
  await grant(a, 2, 'B', false)
  assert.equal(await take(a), null, 'discard queued motion on handoff')
  const saved = (await fresh()).restore(host.checkpoint())
  host.free()
  host = saved
  await advance(2)
  const stopped = hero().position
  assert.ok(!hero().running && !hero().goal && !hero().charger_id)
  await a.mouse.up({ button: 'right' })
  await key(a, 'w')
  assert.equal(await take(a), null, 'observer cannot steer or assign a cabinet')
  await advance(30)
  assert.deepEqual(hero().position, stopped)
  assert.deepEqual(errors, [])
})

test('one drag parks the parts cart and a second restocks it after a field repair', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const fresh = companyLoader(t)
  let host = (await fresh()).live('cart', Date.parse('2027-05-02T12:00:00Z'), JSON.stringify([{
    site: 1, layout: 'Express', seed: 42, supervised: false, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }]))
  t.after(() => host.free())
  const charger = JSON.parse(host.equipment())[0].id
  host.configure_scenario(JSON.stringify({ faults: [{ tick: 1, charger, fault: 'ground_fault' }] }))
  const execute = command => JSON.parse(host.execute(JSON.stringify(command)))
  assert.equal(execute({
    network_id: 'cart', site: 1, installation: 0, action: { kind: 'upgrade', id: 'OemDetect' },
  }).status, 'applied')
  function advance(seconds) {
    let frame
    for (let i = 0; i < seconds; i++) frame = JSON.parse(host.advance(30))
    return frame
  }
  let frame = advance(15)
  const site = () => frame.sites[0]
  const pad = site().outlets[0].pad
  const before = frame.cash_cents
  const { a, errors } = await gameTabs(t, frame, { observer: false })
  async function publish(seconds) {
    frame = withEvents(host, frame, advance(seconds))
    await send(a, frame)
    await observe(a, frame)
    await paint(a)
  }
  async function drag(target) {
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
    assert.equal(await take(a), null, 'holding above a target does not authorize a move')
    await a.mouse.up()
    await paint(a)
    await shown(a, 'Close inspector', false)
    return take(a)
  }
  async function apply(entry, order) {
    const { command } = entry.intent
    assert.equal(command.action.kind, 'hero')
    assert.equal(command.action.order.order, order)
    if (order !== 'restock') assert.deepEqual(command.charger_id, charger)
    const outcome = execute(command)
    assert.equal(outcome.status, 'applied', outcome.reason)
    await reply(a, entry.id, outcome)
  }
  await button(a, 'Hero')
  assert.equal(await drag(null), null, 'a miss leaves the cart in place')
  assert.equal(await drag('PartsLocker'), null, 'the cart is full')
  const park = await drag('Cabinet_' + pad.join('_'))
  assert.equal(park?.requests.length, 1)
  await apply(park.requests[0], 'cart')
  await publish(2)
  const restored = (await fresh()).restore(host.checkpoint())
  host.free()
  host = restored
  await publish(48)
  assert.deepEqual(site().property.cart.stop, { Bay: pad })
  assert.equal(frame.cash_cents, before)
  await inspectCabinet(a, pad)
  await apply(await request(a, 'Send hero', 1), 'repair')
  await button(a, 'Close inspector')
  await publish(50)
  assert.equal(site().outlets[0].active_fault, null)
  assert.deepEqual(site().property.cart.stock, [true, true, true, false])
  assert.equal(frame.cash_cents, before - 20_000)
  await button(a, 'Hero')
  const restock = await drag('PartsLocker')
  assert.equal(restock?.requests.length, 1)
  await apply(restock.requests[0], 'restock')
  await publish(50)
  assert.equal(site().property.cart.stop, 'Locker')
  assert.ok(site().property.cart.stock.every(Boolean))
  assert.equal(frame.cash_cents, before - 20_000)
  assert.deepEqual(errors, [])
})
