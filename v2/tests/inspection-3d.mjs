// The connector model and sample wear are personal. Site equipment,
// charging and the network clock stay under the host's control.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, capture, click, key, mesa, paint, readings, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

const viewport = { width: 1600, height: 900 }
const mode = (p, title) => readings(p, { 'Bench/Title': title, 'Bench/Mode': 'Wear test' })
const detail = (p, value) => readings(p, { 'Bench/Detail': value })

test('saved solo pauses the bench and compares both compatible AC inlets', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'local-bench', viewport })
  const p = await app.solo()
  await click(p, 'Cabinet_6_5')
  await shown(p, 'Garage · work on site')
  const { speed, cash } = await state(p)
  assert.equal(speed, 'Normal')
  await key(p, 'i')
  await shown(p, 'Bench Replace')
  await detail(p, 'J1772     /     Female sockets')
  assert.equal((await state(p)).speed, 'Paused')
  await tap(p, 'Bench Inlet(Ccs1)')
  await readings(p, { 'Bench/Controls': 'Mating faces     ·     Latch at top' })
  await button(p, 'Bench View(Inlet)')
  await detail(p, 'CCS1     /     Male inlet pins')
  await button(p, 'Bench Inlet(J1772)')
  await detail(p, 'J1772     /     Male inlet pins')
  await key(p, 'Escape')
  await shown(p, 'Bench Back', false)
  assert.equal((await state(p)).speed, speed)
  assert.equal((await state(p)).cash, cash)
  assert.deepEqual(app.writes, [])
  app.check()
})

async function drag(page, name, end) {
  await page.bringToFront()
  const { x, y, width, height } = (await state(page)).elements[name]
  assert.ok(width > 0 && height > 0, name)
  await page.mouse.move(x + width / 2, y + height / 2)
  await paint(page)
  await page.mouse.down()
  await paint(page)
  await page.mouse.move(x + end * width, y + height / 2, { steps: 4 })
  await paint(page)
  await page.mouse.up()
  await paint(page)
}

test('both installed roles inspect the selected lead and discard simulated wear without pausing', {
  timeout: mesa ? 900_000 : 300_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'shared-bench', layout: 'Express', viewport })
  const leads = frame => frame.sites[0].property.cabinets.map(c => c.connectors)
  const opening = app.step()
  const a = await app.join()
  const b = await app.join()
  for (const p of app.tabs) {
    await key(p, 'j')
    await shown(p, 'Garage · work on site', false)
    const select = p === a ? button : tap
    await select(p, 'Manage station')
    await select(p, 'Garage')
    await shown(p, 'Inspect Charger 1')
    await select(p, 'Inspect Charger 2')
    await shown(p, 'Close inspector')
    assert.equal((await state(p)).inspector.Name, 'Charger 02')
    if (p === a) await key(p, 'i')
    else await tap(p, 'Inspect connector')
    await mode(p, 'Lead A    ·    0% wear')
    await shown(p, 'Bench Replace', false)
    assert.equal((await state(p)).speed, 'RealTime')
  }
  await drag(a, 'BenchViewport', 0.7)
  await a.mouse.wheel(0, -120)
  await button(a, 'Bench Reset')
  await tap(a, 'Bench Pin(5)')
  await detail(a, 'Socket    /    DC−    ·    DC negative')
  await button(a, 'Bench View(Pinout)')
  await readings(a, { 'Bench/Controls': 'Mating faces     ·     Latch at top', 'Bench/Label(5)': 'DC−' })
  await capture(a, 'controller', 'ccs1-pinout')
  await button(a, 'Bench View(Inlet)')
  await detail(a, 'Pin    /    DC−    ·    DC negative')
  await button(a, 'Bench View(Fit)')
  await readings(a, { 'Bench/Play': 'Pause' })
  await button(a, 'Bench Playback')
  await readings(a, { 'Bench/Play': 'Play' })
  await drag(a, 'BenchTimeline', 0.02)
  const aligned = (await state(a)).readings['Bench/Position']
  await drag(a, 'BenchTimeline', 0.55)
  assert.notEqual((await state(a)).readings['Bench/Position'], aligned)
  await button(a, 'Bench View(Section)')
  await readings(a, { 'Bench/Play': 'Play' })
  assert.match((await state(a)).readings['Bench/Detail'], /^DC\+ .*DC positive/)
  await button(a, 'Bench Reset')
  await readings(a, { 'Bench/Play': 'Pause' })
  await button(a, 'Bench Head(1)')
  await mode(a, 'Lead B    ·    0% wear')
  await tap(b, 'Bench Preview')
  await readings(b, { 'Bench/Mode': 'End test' })
  await drag(b, 'BenchCycles', 0.99)
  assert.match((await state(b)).readings['Bench/Title'], /^Sample .*100% wear$/)
  await mode(a, 'Lead B    ·    0% wear')
  const next = await app.advance(app.sdk.TICK_HZ)
  assert.deepEqual(leads(next), leads(opening))
  for (const p of app.tabs) {
    const game = await state(p)
    assert.equal(game.speed, 'RealTime')
    assert.ok(game.game_time > 1)
  }
  await key(b, 'Escape')
  await mode(b, 'Lead A    ·    0% wear')
  await readings(b, { 'Bench/Summary': '0 cycles     /     0.0 kWh delivered' })
  await tap(b, 'Bench Back')
  await key(a, 'i')
  for (const p of app.tabs) {
    await shown(p, 'Bench Back', false)
    await shown(p, 'Inspect connector')
    await shown(p, 'Garage · work on site', false)
  }
  await tap(b, 'Inspect connector B')
  await mode(b, 'Lead B    ·    0% wear')
  await tap(b, 'Bench Back')
  await shown(b, 'Bench Back', false)
  app.restart()
  await app.resync()
  const restored = await app.advance()
  assert.deepEqual(leads(restored), leads(opening))
  assert.equal(restored.cash_cents, opening.cash_cents)
  assert.deepEqual(app.writes, [])
  app.check()
})
