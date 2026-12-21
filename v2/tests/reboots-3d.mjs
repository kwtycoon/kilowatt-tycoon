// Verify a repair from the charger inspector all the way to the host ledger.
// The observer joins again during paid work in a completely new game tab.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { installedCompany } from './installed-company.mjs'
import { button, capture, feedback, mesa, state } from './game-page.mjs'
import { observe } from './company-page.mjs'

test('reboots follow the current fault and a returning observer sees one repair bill', {
  timeout: mesa ? 1_500_000 : 480_000,
}, async t => {
  const sites = [1, 2].map(site => ({
    site, layout: 'Express', seed: 42, supervised: false, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }))
  const network = 'service'
  const app = await installedCompany(t, {
    networkId: network, sites, nowMs: Date.parse('2027-05-02T12:00:00Z'),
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
    await Promise.all(tabs.map(p => observe(p, frame, site)))
  }
  async function select(p) {
    await app.visit(p, site)
    await app.inspect(p, outlet().pad, p === b)
  }
  async function reading(field, text) {
    await Promise.all(tabs.map(p => p.waitForFunction(({ field, text }) =>
      window.__kwtycoon_bridge?.inspector?.[field]?.includes(text), { field, text })))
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
