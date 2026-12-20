// Control two supervised stations from the real inspector. The second
// visit reuses the first cabinet after a Wasm restore and a physical exit.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { button, click, feedback, key, mesa, shown, state } from './game-page.mjs'
import {
  companyLoader, gameTabs, inspectCabinet, observe, reply, request, send, take, withEvents,
} from './company-page.mjs'

const visit = (location, tick, visit) => ({
  location, tick, visit, energy_kwh: 2, patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
})

test('decline, pause, resume and stop only the selected visit', {
  timeout: mesa ? 1_200_000 : 360_000,
}, async t => {
  const freshGuest = companyLoader(t)
  const sites = [1, 2].map(site => ({
    site, layout: 'Express', seed: 42, supervised: true, random_faults: false,
    utc_offset_seconds: 0, arrivals_until: 0,
  }))
  const network = 'sessions'
  let host = (await freshGuest()).live(network, Date.parse('2027-05-02T12:00:00Z'), JSON.stringify(sites))
  t.after(() => host.free())
  host.configure_scenario(JSON.stringify({
    arrivals: [visit(1, 2, 'first'), visit(2, 2, 'denied'), visit(1, 1800, 'next')],
  }))
  const step = () => JSON.parse(host.advance(30))
  const first = f => f.sites[0].outlets[1]
  const second = f => f.sites[1].outlets[1]
  let frame = step()
  while (frame.tick < 1500 && !(first(frame).awaiting_admission && second(frame).awaiting_admission)) frame = step()
  assert.equal(first(frame).contact.visit, 'first')
  assert.equal(second(frame).contact.visit, 'denied')
  const { a, b, tabs, errors } = await gameTabs(t, frame)
  let site = 0
  const selected = () => frame.sites[site].outlets[1]
  const execute = cmd => JSON.parse(host.execute(JSON.stringify(cmd)))
  async function publish(next) {
    frame = withEvents(host, frame, next)
    for (const p of tabs) {
      await send(p, frame)
      await observe(p, frame, site)
    }
  }
  async function meter() {
    const o = selected()
    const { visit, attempt, session } = o.contact
    const label = session ? 'Session ' + session.serial : 'Attempt ' + attempt.number
    const parts = ['Cabinet ' + o.charger_id.serial, visit, label, 'Meter ' + o.wh.toFixed(1) + ' Wh']
    if (o.paused_session) parts.push('Paused')
    for (const p of tabs) {
      await p.waitForFunction(parts => parts.every(text =>
        window.__kwtycoon_bridge?.inspector?.Meter?.includes(text)), parts)
      const panel = (await state(p)).inspector
      assert.match(panel.Driver, /Sedan · CCS1/)
      assert.match(panel.Progress, /\/2\.0 kWh/)
      assert.equal(panel.Meter.includes('Paused'), !!o.paused_session)
      if (o.paused_session) assert.equal(panel.Status, 'Suspended')
    }
  }
  async function inspect(index) {
    site = index
    for (const p of tabs) {
      if ((await state(p)).viewed_site_id !== site + 1) {
        await button(p, 'Choose station')
        await click(p, 'VisitSite_' + (site + 1))
        await observe(p, frame, site)
      }
      await inspectCabinet(p, selected().pad)
    }
    await meter()
  }
  async function control(name, input, status, defer = false) {
    await shown(b, name, false)
    assert.equal(await take(b), null)
    const { id, intent: { command } } = await request(a, name, 1)
    const o = selected()
    assert.equal(command.network_id, network)
    assert.equal(command.site, site + 1)
    assert.deepEqual(command.charger_id, o.charger_id)
    assert.deepEqual(command.action, { kind: 'operate', input: { ...input, outlet: 1, attempt: o.attempt } })
    const result = execute(command)
    assert.equal(result.status, status, result.reason)
    if (!defer) await reply(a, id, result)
    return { command, id, result }
  }

  await inspect(1)
  await control('Decline visit', { kind: 'admission', allow: false, visit: 'denied' }, 'pending')
  await feedback(a, 'Waiting for disconnect')
  let declined = step()
  while (second(declined).contact && declined.tick < frame.tick + 600) declined = step()
  assert.equal(second(declined).contact, null)
  assert.equal(second(declined).receipts, 0)
  assert.equal(second(declined).wh, 0)
  await publish(declined)
  await feedback(a, 'Disconnected')
  for (const p of tabs) await button(p, 'Close inspector')
  await inspect(0)
  // Cycling and framing a lead are local, even with a visit selected.
  const original = (await state(b)).inspector.Meter
  await key(b, 'BracketRight')
  assert.notEqual((await state(b)).inspector.Meter, original)
  assert.equal((await state(a)).inspector.Meter, original)
  await key(b, 'BracketLeft')
  for (const code of ['z', 'm', 'k', 'k']) await key(b, code)
  assert.equal(await take(b), null)
  await meter()
  const admit = await control('Admit visit', { kind: 'admission', allow: true, visit: 'first' }, 'pending')
  assert.equal(execute(admit.command).status, 'rejected')
  await publish(step())
  const active = selected()
  assert.ok(active.charging && active.wh > 0)
  await meter()
  await control('Pause charging', { kind: 'set_suspended', suspended: true }, 'applied')
  await publish(step())
  assert.equal(selected().status, 'suspended')
  assert.equal(selected().kw, 0)
  assert.equal(selected().wh, active.wh)
  await meter()
  assert.deepEqual(selected().paused_session, active.contact.session)
  const saved = host.checkpoint()
  const resumed = (await freshGuest()).restore(saved)
  host.free()
  host = resumed
  await control('Resume charging', { kind: 'set_suspended', suspended: false }, 'applied')
  await publish(step())
  assert.deepEqual(selected().contact, active.contact)
  assert.ok(selected().kw > 0 && selected().wh > active.wh)
  await meter()

  // This outcome arrives after its physical transition. A duplicate or a
  // reply to a previous visit cannot confirm a subsequent driver's sale.
  const stop = await control('Stop charging', { kind: 'stop' }, 'pending', true)
  assert.equal(execute(stop.command).status, 'rejected')
  await publish(step())
  await reply(a, stop.id, stop.result)
  await feedback(a, 'Charging stopped')
  await reply(a, stop.id, stop.result, false)
  assert.equal(selected().receipts, 1)
  const paid = selected().wh
  let next = step()
  while (!first(next).awaiting_admission && next.tick < 3300) next = step()
  assert.equal(first(next).contact.visit, 'next')
  await publish(next)
  assert.equal(selected().receipts, 1)
  assert.equal(selected().wh, paid)
  assert.equal(second(frame).receipts, 0)
  const events = JSON.parse(host.events_since(0n)).events.map(e => e.event)
  for (const key of ['charging_started', 'charging_suspended', 'charging_resumed', 'charging_stopped']) {
    assert.equal(events.filter(e => e[key]).length, 1, key)
  }
  assert.deepEqual(events.filter(e => e.authorization_decided).map(e => e.authorization_decided.allow), [false, true])
  await meter()
  await control('Admit visit', { kind: 'admission', allow: true, visit: 'next' }, 'pending')
  await publish(step())
  assert.equal(execute(stop.command).status, 'rejected')
  await publish(step())
  assert.ok(selected().charging && selected().wh > paid)
  assert.equal(selected().receipts, 1)
  assert.notDeepEqual(selected().contact.session, active.contact.session)
  await meter()
  const last = selected()
  for (const open of [true, false]) {
    await shown(b, 'Toggle charger breaker', false)
    const { id, intent: { command } } = await request(a, 'Toggle charger breaker', 1)
    assert.deepEqual(command, {
      network_id: network, site: 1, installation: 0, charger_id: last.charger_id,
      action: { kind: 'operate', input: { kind: 'breaker', outlet: 1, open } },
    })
    const result = execute(command)
    assert.equal(result.status, 'applied', result.reason)
    await reply(a, id, result)
    await publish(step())
    assert.equal(selected().breaker_open, open)
    assert.equal(selected().isolated, open)
    assert.equal(selected().wh, last.wh)
    assert.equal(selected().receipts, 2)
    assert.equal(second(frame).isolated, false)
    for (const page of tabs) {
      await page.waitForFunction(open =>
        (window.__kwtycoon_bridge?.inspector?.Status === 'Breaker open') === open, open)
    }
    if (open) {
      await shown(a, 'Toggle availability', false)
      const restored = (await freshGuest()).restore(host.checkpoint())
      host.free()
      host = restored
    }
  }
  assert.deepEqual(errors, [])
})
