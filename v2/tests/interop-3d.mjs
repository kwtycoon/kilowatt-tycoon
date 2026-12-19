// Exercise the ordinary game UI alongside the independent protocol peers.
// Only public frames and the originating tab's outcome enter the browser.
import assert from 'node:assert/strict'
import { observe } from './company-page.mjs'
import { button, click, embeddedTab, gameContext, shown, state } from './game-page.mjs'

export async function watch(t, url, initial) {
  const errors = []
  const ctx = await gameContext(t, {
    viewport: { width: 1280, height: 720 }, reducedMotion: 'reduce',
  }, () => errors.forEach(error => t.diagnostic(error)))
  await ctx.route('**/*', route => new URL(route.request().url()).origin === url
    ? route.continue() : route.abort())
  const a = await embeddedTab(ctx, url, errors)
  const b = await embeddedTab(ctx, url, errors)
  await shown(a, 'Release control')
  await shown(b, 'Release control', false)
  await button(b, 'Choose station')
  await click(b, 'VisitSite_2')
  await observe(b, initial, 1)

  // Keep one cabinet on each grid open. Check the values the game
  // presents in the inspectors alongside aggregate power and energy.
  const tabs = [a, b]
  for (const [i, tab] of tabs.entries()) {
    const { pad } = initial.sites[i].outlets[0]
    await click(tab, 'Cabinet_' + pad.join('_'))
    await shown(tab, 'Close inspector')
  }
  async function inspect(frame) {
    for (const [i, tab] of tabs.entries()) {
      await observe(tab, frame, i)
      const outlet = frame.sites[i].outlets[0]
      if (!outlet.charging) continue
      const expected = 'Meter ' + outlet.wh.toFixed(1) + ' Wh'
      await tab.waitForFunction(text => window.__kwtycoon_bridge?.inspector?.Meter?.includes(text), expected)
      const panel = (await state(tab)).inspector
      assert.ok(panel.Meter.includes(outlet.contact.visit))
    }
    assert.deepEqual(errors, [])
  }

  async function limit(kw) {
    // Drive the installed page. Never inject the command or the outcome.
    const name = kw === null ? 'Clear cap' : 'Limit to 60 kW'
    if (kw === null) {
      const meter = (await state(a)).inspector.Meter
      assert.match(meter, /Effective cap 20 kW/)
      assert.match(meter, /Operator 60 kW/)
    }
    const [response] = await Promise.all([
      a.waitForResponse(reply => reply.url() === url + '/poll' && !!reply.request().postDataJSON()?.batch),
      button(a, name),
    ])
    assert.equal(response.status(), 200)
    const { batch } = response.request().postDataJSON()
    const { replies } = await response.json()
    assert.equal(batch.requests.length, 1)
    const [{ id, intent: { command } }] = batch.requests
    assert.equal(command.network_id, initial.network_id)
    assert.equal(command.site, initial.sites[0].id)
    assert.deepEqual(command.charger_id, initial.sites[0].outlets[0].charger_id)
    assert.deepEqual(command.action, { kind: 'operate', input: { kind: 'limit', outlet: 0, kw, until: null } })
    assert.deepEqual(replies.map(r => [r.request, r.outcome.status]), [[id, 'applied']])
  }

  return { inspect, limit }
}
