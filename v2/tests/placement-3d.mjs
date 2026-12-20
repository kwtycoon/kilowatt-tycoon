// Drag across confirmed placements while an observer follows the same lot.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { key, mesa, paint, state } from './game-page.mjs'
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
