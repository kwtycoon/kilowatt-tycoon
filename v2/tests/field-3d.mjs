import assert from 'node:assert/strict'
import { test } from 'node:test'
import { handoff, serviceHost } from './installed-company.mjs'
import { button, feedback, key, mesa, paint, shown, state, tap } from './game-page.mjs'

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
