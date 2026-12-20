// Include the operator's own work in a technician's displayed rate, by
// physical serial. Reusing a job or merely watching cannot bill for parts.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, capture, key, mesa, paint, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

async function checkPhoneRepair(page) {
  const desktop = page.viewportSize()
  await page.bringToFront()
  await page.setViewportSize({ width: 844, height: 390 })
  await readings(page, { 'Charger/Meter': 'Meter' })
  await paint(page)
  const { elements, inspector } = await state(page)
  assert.equal(inspector.SessionTitle, undefined)
  assert.equal(inspector.Connector, 'Inspect CCS1 A\nDamaged')
  const dispatch = elements['Button_Dispatch technician']
  const bottom = elements.Button_Camera.y
  assert.ok(dispatch.y + dispatch.height <= bottom, 'Dispatch must fit above the toolbar')
  await capture(page, 'controller', 'damaged-cable')

  // The scaled panel used to ignore swipes in its visible right padding.
  const details = elements['Button_Charger details']
  if (details.y + details.height > bottom) {
    const close = elements['Button_Close inspector']
    const x = Math.floor(close.x + close.width + 3)
    if (page.context().browser().browserType().name() === 'chromium') {
      const touch = await page.context().newCDPSession(page)
      for (const [type, y] of [['touchStart', 288], ['touchMove', 240], ['touchMove', 180],
        ['touchMove', 124], ['touchEnd']]) {
        await touch.send('Input.dispatchTouchEvent', { type, touchPoints: y ? [{ x, y }] : [] })
        await paint(page)
      }
      await touch.detach()
    } else {
      await page.mouse.move(x, 288)
      await page.mouse.wheel(0, 164)
    }
    await page.waitForFunction(bottom => {
      const box = window.__kwtycoon_bridge.elements['Button_Charger details']
      return box.y + box.height <= bottom
    }, bottom)
  }
  await tap(page, 'Charger details')
  await shown(page, 'Dispatch technician', false)
  await tap(page, 'Charger details')
  await shown(page, 'Dispatch technician')
  await page.setViewportSize(desktop)
  await readings(page, { 'Charger/Meter': 'Meter [M]' })
}

test('repair a lead with H and quote prior work and a guard at two different cabinets', {
  timeout: mesa ? 900_000 : 300_000,
}, async t => {
  const app = await installedCompany(t, {
    networkId: 'rates', nowMs: Date.parse('2027-05-02T12:00:00Z'),
    viewport: { width: 1600, height: 900 },
    sites: [{ layout: 'Express', site: 24, seed: 42, utc_offset_seconds: 0,
      supervised: false, random_faults: false, arrivals_until: 0 }],
  })
  const [first, second] = app.sdk.readEquipment(app.company)
  app.sdk.configureScenario(app.company, {
    faults: [
      { tick: 1, charger: first.id, fault: 'cable_damage' },
      { tick: 2550, charger: first.id, fault: 'ground_fault' },
      { tick: 6900, charger: second.id, fault: 'ground_fault' },
    ],
    technician: { available_from: 1, available_until: 99999, travel_ticks: 90, repair_ticks: 90 },
  })
  const to = tick => app.advance(tick - app.frame.tick)
  const site = () => app.frame.sites[0]
  const property = () => site().property
  const jobs = () => Object.values(app.frame.calendar.orders)
  const execute = cmd => app.sdk.executeGame(app.company, cmd)
  const compare = async (field, pattern) => {
    for (const p of app.tabs) assert.match((await state(p)).inspector[field], pattern, field)
  }
  app.step()
  app.arrange({ kind: 'upgrade', id: 'OemDetect' })
  const start = await to(450)
  const a = await app.join()
  let b = await app.join()
  assert.equal(property().cart.stop, 'Entrance')
  for (const p of app.tabs) await app.inspect(p, first.pad, p === b)
  await compare('Connector', /Inspect CCS1 A .*\nDamaged/)
  await compare('ConnectorB', /Inspect CCS1 B\n\d+% wear/)
  await compare('Status', /^Cable A · Damaged$/)
  await capture(b, 'observer', 'damaged-cable')
  await compare('Tech', /Available .*\$150\/h/)
  await compare('Hero', /^Bring cart /)
  await checkPhoneRepair(a)
  assert.deepEqual(app.writes, [], 'scrolling and opening details must not order a repair')
  await key(b, 'h')
  assert.deepEqual(app.writes, [])
  // The solo debug chord must never dispatch the controller's cart.
  await a.bringToFront()
  await a.keyboard.down('Shift')
  try {
    await key(a, 'h')
  } finally {
    await a.keyboard.up('Shift')
  }
  await app.advance(1)
  assert.deepEqual(app.writes, [], 'Shift+H cannot send a hero or inject a fault')
  assert.equal(property().cart.stop, 'Entrance')
  const order = (p, status) => app.command(p, () => key(p, 'h'), status)
  const move = await order(a)
  assert.deepEqual(move.command.action, { kind: 'hero', order: { order: 'cart', outlet: 0 } })
  await to(1950)
  assert.deepEqual(property().cart.stop, { Bay: first.pad })
  await compare('Hero', /Repair with .*\$350/)
  const { command: repair } = await order(a)
  assert.deepEqual(repair.charger_id, first.id)
  assert.deepEqual(repair.action.order, {
    order: 'repair', outlet: 0, incident: site().incidents[0], price: 350,
  })
  await to(2010)
  assert.equal(property().hero.assignment.activity, 'Repairing')
  assert.equal(app.frame.cash_cents, start.cash_cents)
  await compare('Guidance', /Parts .*\$350 .*Paid on completion/)
  app.restart()
  await to(2160)
  const changed = property().cabinets[0].connectors
  assert.deepEqual(changed.revision, [1, 0], 'only lead A was replaced')
  assert.deepEqual(property().cart.stock, [false, true, true, true])
  assert.equal(app.frame.cash_cents, start.cash_cents - 35000)
  await compare('Guidance', /^On guard\. Your hero will free stuck plugs\.$/)
  await compare('Status', /^Available$/)
  await compare('Connector', /Inspect CCS1 A.*\n0% wear/)
  await to(3030)
  assert.equal(execute(repair).status, 'rejected')
  await b.close()
  b = await app.join()
  // The guard now stands in front of the first cabinet. Pick the
  // unobstructed neighbor and step back to the guarded one.
  await app.inspect(b, second.pad, true)
  await tap(b, 'Previous charger')
  await compare('Tech', /Available .*\$300\/h/)
  const firstCall = await app.command(a, 'Dispatch technician', 'pending')
  await to(5250)
  assert.equal(execute(firstCall.command).status, 'rejected')
  assert.equal(jobs()[0].invoice_cents, 20050, 'six seconds at twice the base rate, plus parts')
  await compare('Meter', /Complete .*\$200\.50/)

  for (const p of app.tabs) await button(p, 'Next charger')
  await compare('Hero', /^Send .* to guard/)
  const guard = await order(a)
  assert.deepEqual(guard.command.charger_id, second.id)
  assert.deepEqual(guard.command.action.order, { order: 'guard', outlet: 1 })
  await to(6700)
  assert.deepEqual(property().hero.pad, second.pad)
  await compare('Hero', /^Recall .*On guard/)
  await to(7380)
  await compare('Tech', /Available .*\$225\/h/)
  const call = await app.command(a, () => tap(a, 'Dispatch technician'), 'pending')
  assert.deepEqual(call.command.charger_id, second.id)
  await to(7410)
  app.restart()
  await to(9720)
  // Same site, no additional travel. The second physical serial had
  // a guard but no prior repair. Round $0.1875 just once at settlement.
  assert.deepEqual(jobs().map(j => [j.status, j.attempt, j.eta - j.filed, j.work, j.invoice_cents]), [
    ['Resolved', 1, 90, 90, 20050], ['Resolved', 1, 0, 90, 20019],
  ])
  await compare('Meter', /Complete .*\$200\.19/)
  assert.equal(app.frame.cash_cents, start.cash_cents - 35000 - 20050 - 20019)
  assert.deepEqual(property().cabinets[0].connectors, changed)
  assert.deepEqual(property().cart.stock, [false, true, true, true])
  const recall = await order(a)
  assert.deepEqual(recall.command.action.order, { order: 'recall' })
  await to(11310)
  assert.equal(property().hero.assignment.activity, 'Idle')
  assert.equal(property().hero.pad, null)
  for (const p of app.tabs) {
    await shown(p, 'Garage · work on site', false)
    await button(p, 'Close inspector')
  }
  const cash = app.frame.cash_cents
  await key(b, 'r')
  assert.equal(app.writes.length, 6, 'a viewer cannot order restocking')
  const stock = await app.command(a, () => key(a, 'r'))
  assert.deepEqual(stock.command.action.order, { order: 'restock' })
  await to(14910)
  assert.equal(property().cart.stop, 'Locker')
  assert.ok(property().cart.stock.every(Boolean))
  await key(a, 'r')
  await app.advance(30)
  assert.equal(app.frame.cash_cents, cash)
  assert.equal(app.writes.length, 7, 'a full cart does not start a second trip')
  app.check()
})
