// Verify a repair from the charger inspector all the way to the host ledger.
// The observer joins again during paid work in a completely new game tab.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, click, feedback, mesa, state } from './game-page.mjs'
import {
  companyLoader, gameTabs, inspectCabinet, observe, reply, request, send, take, withEvents,
} from './company-page.mjs'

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
