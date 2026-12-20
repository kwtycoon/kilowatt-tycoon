// Drag across confirmed placements while an observer follows the same lot.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, click, feedback, key, mesa, paint, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'
import { companyLoader, gameTabs, observe, reply, send, take, withEvents } from './company-page.mjs'

test('one drag edits two cabinets against successive confirmed installations', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const Trial = await companyLoader(t)()
  const host = Trial.live('edits', Date.parse('2027-05-02T12:00:00Z'), JSON.stringify([{
    layout: 'Express', site: 1, seed: 42, utc_offset_seconds: 0, random_faults: false, arrivals_until: 0,
  }]))
  t.after(() => host.free())
  let frame = JSON.parse(host.advance(30))
  const { a, b, tabs, errors } = await gameTabs(t, frame)
  const pads = frame.sites[0].outlets.slice(0, 2).map(o => o.pad)
  const name = pad => 'Cabinet_' + pad.join('_')
  async function drag(page) {
    await key(page, 'x')
    const view = await state(page)
    assert.equal(view.selected_build_tool, 'Sell')
    const move = async pad => {
      const { x, y, width, height } = view.elements[name(pad)]
      await page.mouse.move(x + width / 2, y + height / 2)
      await paint(page)
    }
    await move(pads[0])
    await page.mouse.down()
    await paint(page)
    await move(pads[1])
    await move(pads[0])
    await page.mouse.up()
    await paint(page)
  }
  await drag(b)
  assert.equal(await take(b), null, 'observers cannot sell')
  await key(b, 'Escape')
  await drag(a)
  for (const [revision, pad] of pads.entries()) {
    const batch = await take(a)
    assert.equal(batch?.requests.length, 1)
    const { id, intent: { command } } = batch.requests[0]
    assert.equal(command.installation, revision)
    assert.equal(command.action.tool, 'Sell')
    assert.deepEqual(command.action.tile, pad)
    assert.equal(await take(a), null, 'do not guess the result of a sale')
    const sale = JSON.parse(host.execute(JSON.stringify(command)))
    assert.equal(sale.status, 'applied', sale.reason)
    const stale = JSON.parse(host.execute(JSON.stringify(command)))
    assert.equal(stale.status, 'rejected')
    assert.equal(stale.reason, 'station equipment changed')
    const before = frame.cash_cents
    frame = withEvents(host, frame, JSON.parse(host.advance(1)))
    assert.equal(frame.sites[0].installation, revision + 1)
    assert.ok(frame.cash_cents > before)
    for (const p of tabs) {
      await send(p, frame)
      await observe(p, frame)
      await p.waitForFunction(({ cash, name }) => {
        const game = window.__kwtycoon_bridge
        return game.cash === cash && !game.elements[name]
      }, { cash: frame.company.game.cash, name: name(pad) })
    }
    assert.equal(await take(a), null, 'a snapshot alone cannot acknowledge this request')
    await reply(a, id, sale)
    await reply(a, id, sale, false)
  }
  assert.equal(await take(a), null, 'the repeated cell was already sold')
  assert.equal(await take(b), null)
  assert.deepEqual(errors, [])
})

test('touch purchase retries one lost HTTP response across restart and station change', {
  timeout: mesa ? 900_000 : 300_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'purchase' })
  const opening = app.step()
  const [site, other] = opening.sites
  const [a, b] = [await app.join(), await app.join()]
  const target = 'BuildTarget_6_5'
  const pad = [6, 5]
  const name = 'Cabinet_' + pad.join('_')
  const enter = async page => {
    await key(page, 'Digit1')
    await page.waitForFunction(k => window.__kwtycoon_bridge.elements[k]?.width > 0, target)
    assert.equal((await state(page)).selected_build_tool, 'ChargerL2')
  }
  const close = async page => {
    await key(page, 'Escape')
    if ((await state(page)).elements['Button_Close station panel']?.width) await key(page, 'Escape')
    await shown(page, 'Close station panel', false)
  }
  await enter(b)
  await click(b, target, true)
  await feedback(b, 'View only')
  assert.equal((await state(b)).cash, opening.company.game.cash)
  assert.ok(!(await state(b)).elements[name])
  await close(b)
  assert.deepEqual(app.writes, [])

  let dropped = false
  await a.route('**/poll', async route => {
    const command = route.request().postDataJSON().batch?.requests[0]?.intent.command
    if (dropped || command?.action.kind !== 'build') return route.continue()
    const response = await route.fetch()
    assert.equal((await response.json()).replies[0].outcome.status, 'applied')
    app.restart()
    dropped = true
    await route.abort('failed')
  })
  await enter(a)
  const { command } = await app.command(a, () => click(a, target, true))
  assert.ok(dropped)
  assert.equal(command.site, site.id)
  assert.equal(command.installation, site.installation)
  assert.equal(command.action.tool, 'ChargerL2')
  assert.deepEqual(command.action.tile, pad)
  assert.equal(app.writes.length, 2)
  assert.deepEqual(app.writes[0], app.writes[1], 'retry must return the original receipt')
  const after = await app.advance(app.sdk.TICK_HZ)
  assert.equal(after.cash_cents, opening.cash_cents - 300_000)
  assert.equal(after.sites[0].installation, site.installation + 1)
  assert.equal(after.sites[0].outlets.length, site.outlets.length + 1)
  assert.equal(after.sites[1].installation, other.installation)
  await close(a)
  for (const p of app.tabs) {
    await p.waitForFunction(k => window.__kwtycoon_bridge.elements[k]?.width > 0, name)
    const view = await state(p)
    assert.equal(view.cash, 997000)
    assert.equal(view.readings['Deck/Cash'], '$997,000')
    await app.inspect(p, pad, true)
    assert.match((await state(p)).inspector.Power, /11[.]5 kW/)
    await tap(p, 'Close inspector')
  }
  t.diagnostic('The lost receipt was replayed with one debit on both tabs')

  await app.visit(a, 1)
  assert.ok(!(await state(a)).elements[name])
  assert.equal((await state(a)).selected_build_tool, null)
  assert.equal((await state(b)).viewed_site_id, site.id)
  // A new request carrying the old purchase is not the original HTTP retry.
  const stale = app.sdk.executeGame(app.company, command)
  assert.equal(stale.status, 'rejected')
  assert.equal(stale.reason, 'station equipment changed')
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(a, 'Network control')
  await shown(b, 'Release control')
  app.restart()
  const restored = await app.advance()
  assert.equal(restored.cash_cents, after.cash_cents)
  assert.deepEqual(restored.sites.map(s => s.installation), after.sites.map(s => s.installation))
  assert.equal(app.writes.length, 2)
  app.check()
})
