// Deliver a real admission receipt after another player has taken over.
// Exercise both tab-local history and company activity on the installed page.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, key, mesa, paint, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

const arrival = (location, tick, visit) => ({
  location, tick, visit, energy_kwh: 8, patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
})

const unread = (page, count) => page.waitForFunction(n => window.__kwtycoon_bridge.unread === n, count)
const once = (page, name) => page.waitForFunction(title =>
  window.__kwtycoon_bridge.notices.filter(value => value === title).length === 1, name)

async function contact(app, index, deadline) {
  const outlet = () => app.frame.sites[index].outlets[1]
  while (app.frame.tick < deadline && !outlet().awaiting_admission) app.step(app.sdk.TICK_HZ)
  assert.ok(outlet().awaiting_admission)
  await app.advance()
  return outlet()
}

test('a handoff drops an old admission reply and resync preserves each bell independently', {
  timeout: mesa ? 900_000 : 300_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'alerts', layout: 'Express' })
  app.sdk.configureScenario(app.company, { arrivals: [
    arrival(24, 2, 'first'), arrival(41, 1500, 'second'),
  ] })
  app.step()
  const a = await app.join()
  const b = await app.join()
  const first = await contact(app, 0, 1400)
  await tap(a, 'Dismiss notification')
  await unread(a, 0)
  await unread(b, 1)
  const original = (await state(b)).activity.find(x => x.unread)
  assert.equal(original.detail, 'Waiting for admission')
  assert.match(original.station, /#24$/)
  app.restart()
  await app.resync()
  for (const p of app.tabs) {
    await shown(p, 'Review visit', false)
    const entries = (await state(p)).activity.filter(x => x.sequence === original.sequence)
    assert.deepEqual(entries, [{ ...original, unread: p === b }])
  }
  await tap(b, 'Notifications')
  await unread(b, 0)
  await key(b, 'Escape')
  assert.deepEqual(app.writes, [])
  t.diagnostic('Dismissal, unread history and full resync passed')

  await app.inspect(a, first.pad)
  const delayed = await app.command(a, 'Admit visit', 'pending', { defer: true })
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(a, 'Network control')
  await shown(b, 'Release control')
  await app.advance(3 * app.sdk.TICK_HZ)
  assert.ok(app.frame.sites[0].outlets[1].charging)
  const late = a.waitForResponse(async r => r.url() === app.origin + '/poll' &&
    (await r.json()).replies.some(x => x.request === delayed.id))
  delayed.deliver()
  await late
  await paint(a)
  for (const p of app.tabs) {
    const view = await state(p)
    assert.doesNotMatch(view.feedback ?? '', /Admit visit|Charging started/)
    assert.equal(view.activity.filter(n => n.detail.startsWith('Session 1 started')).length, 1)
    assert.equal(view.activity.filter(n => n.detail === 'Visit admitted').length, 1)
  }
  assert.equal(app.writes.length, 1)
  await button(a, 'Close inspector')
  t.diagnostic('Old receipt ignored and charging recorded once')

  await app.visit(b, 1)
  const second = await contact(app, 1, 3000)
  await tap(b, 'Review visit')
  await shown(b, 'Admit visit')
  await shown(a, 'Review visit', false)
  assert.match((await state(b)).inspector.Meter, /second/)
  assert.equal(second.contact.visit, 'second')
  for (const p of app.tabs) {
    const waiting = (await state(p)).activity.find(x => x.detail === 'Waiting for admission')
    assert.match(waiting.station, /#41$/)
    assert.equal(waiting.unread, p === a)
  }
  await button(b, 'Close inspector')
  assert.equal((await state(a)).viewed_site_id, 24)
  await app.resync()
  await unread(a, 1)
  await unread(b, 0)
  assert.equal(app.writes.length, 1)
  app.check()
})

test('host storage failure, retry and recovery reach both tabs once at the same tick', {
  timeout: mesa ? 600_000 : 180_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'storage' })
  const { HostSaveState } = app.sdk
  const opening = app.step()
  const a = await app.join()
  const b = await app.join()
  app.reportSave(1, HostSaveState.Stored)
  await app.resync()
  for (const p of app.tabs) assert.ok(!(await state(p)).notices.some(n => n.startsWith('Host ')))
  app.reportSave(2, HostSaveState.Failed)
  await once(a, 'Host save failed')
  await tap(a, 'Dismiss notification')
  await unread(a, 0)
  await unread(b, 1)
  app.reportSave(3, HostSaveState.Retrying)
  for (const p of app.tabs) await once(p, 'Host retrying save')
  app.restart()
  app.reportSave(4, HostSaveState.Stored)
  for (const p of app.tabs) await once(p, 'Host save restored')
  app.reportSave(2, HostSaveState.Failed)
  await app.resync()
  for (const p of app.tabs) {
    const { notices, game_time } = await state(p)
    assert.deepEqual(notices.filter(n => n.startsWith('Host ')), [
      'Host save restored', 'Host retrying save', 'Host save failed',
    ])
    assert.ok(Math.abs(game_time - opening.sites[0].local_seconds) < 0.01)
    assert.equal(await p.evaluate(() => localStorage.getItem('kwtycoon.company.a')), null)
  }
  assert.deepEqual(app.writes, [])
  app.check()
})
