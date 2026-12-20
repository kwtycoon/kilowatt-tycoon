// Use the installed page and PlayerHost over HTTP. Only the simulated clock
// is driven by the test. No test callback submits or acknowledges a command.
import assert from 'node:assert/strict'
import { join, resolve } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { observe } from './company-page.mjs'
import { button, click, embeddedTab, gameContext, key, mesa, shown, state, tap } from './game-page.mjs'
import { installHost } from './installed-host.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const game = resolve(root, process.env.KWT_GAME_DIST ?? 'target/kwt-game-web')

test('installed page preserves a single interrupted sale across handoff and a lost breaker reply', {
  timeout: mesa ? 1_200_000 : 360_000,
}, async t => {
  // Node runs after hooks in registration order. Capture and close the
  // tabs before the HTTP host goes away or teardown will fake a disconnect.
  const errors = []
  const ctx = await gameContext(t, {
    viewport: { width: 1600, height: 900 }, hasTouch: true, reducedMotion: 'reduce',
  }, () => errors.forEach(error => t.diagnostic(error)))
  const installed = installHost(t, root)
  const { Host, serve, Layout, TICK_HZ, PlayerInputKind, CommandStatus, configureScenario, readReport } =
    await import(pathToFileURL(join(installed, 'examples/node.mjs')))
  let host = Host.live({
    networkId: 'power-panel', nowMs: Date.parse('2027-05-02T12:00:00Z'),
    sites: [23, 41].map(site => ({
      site, layout: Layout.Express, seed: 42, supervised: true, random_faults: false,
      utc_offset_seconds: 0, arrivals_until: 0,
    })),
  })
  configureScenario(host.company, { arrivals: [{
    location: 23, tick: 2, visit: 'tour', energy_kwh: 2, patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
  }] })
  const step = () => JSON.parse(host.company.advance(TICK_HZ))
  let frame = step()
  const unit = () => frame.sites[0].outlets[1]
  while (!unit().awaiting_admission && frame.tick < 50 * TICK_HZ) frame = step()
  assert.equal(unit().contact.visit, 'tour')
  const charger = unit().charger_id

  // The page keeps its connection tokens when the application replaces its
  // company and player sessions together. Only this wrapper owns the guest.
  const server = await serve(game, { host: {
    compatibility: () => host.compatibility(),
    join: now => host.join(now),
    leave: token => host.leave(token),
    poll: (token, now, request) => host.poll(token, now, request),
  } })
  t.after(() => server.close())
  t.after(() => host.company.free())
  const url = 'http://127.0.0.1:' + server.address().port
  const attempts = []
  await ctx.route('**/*', async route => {
    const request = route.request()
    const target = new URL(request.url())
    if (target.origin !== url) return route.abort()
    if (target.pathname !== '/poll') return route.continue()
    const { batch } = request.postDataJSON()
    const input = batch?.requests[0]?.intent.command?.action.input
    if (input?.kind !== PlayerInputKind.Breaker || !input.open) return route.continue()
    const response = await route.fetch()
    const { replies } = await response.json()
    attempts.push({ batch, replies })
    if (attempts.length === 1) {
      // Lose the reply after the cut, before the next meter interval.
      const before = host
      host = Host.restore(before.checkpoint())
      before.company.free()
      return route.abort('failed')
    }
    await route.fulfill({ response })
  })

  const a = await embeddedTab(ctx, url, errors)
  const b = await embeddedTab(ctx, url, errors)
  const tabs = [a, b]
  for (const page of tabs) {
    await observe(page, frame)
    await click(page, 'Cabinet_' + unit().pad.join('_'))
    await shown(page, 'Close inspector')
  }

  async function operate(page, label, kind, expected = CommandStatus.Applied) {
    const received = page.waitForResponse(response => response.url() === url + '/poll' &&
      response.request().postDataJSON().batch?.requests[0]?.intent.command?.action.input?.kind === kind)
    const [response] = await Promise.all([received, page === a ? button(page, label) : tap(page, label)])
    const { batch } = response.request().postDataJSON()
    const { replies } = await response.json()
    assert.equal(batch.requests.length, 1)
    const [{ id, intent: { command } }] = batch.requests
    assert.equal(command.site, 23)
    if (kind !== PlayerInputKind.MainBreaker) assert.deepEqual(command.charger_id, charger)
    assert.equal(replies.length, 1)
    assert.equal(replies[0].request, id)
    assert.equal(replies[0].outcome.status, expected, replies[0].outcome.reason)
    frame = step()
    for (const tab of tabs) await observe(tab, frame)
  }

  await shown(b, 'Admit visit', false)
  await operate(a, 'Admit visit', PlayerInputKind.Admission, CommandStatus.Pending)
  const active = unit()
  assert.ok(active.charging && active.wh > 0)
  await operate(a, 'Pause charging', PlayerInputKind.SetSuspended)
  assert.equal(unit().kw, 0)
  assert.equal(unit().wh, active.wh)
  for (const page of tabs) assert.equal((await state(page)).inspector.Status, 'Suspended')
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(a, 'Network control')
  await shown(b, 'Release control')
  await shown(a, 'Toggle charger breaker', false)
  await operate(b, 'Resume charging', PlayerInputKind.SetSuspended)
  assert.deepEqual(unit().contact.session, active.contact.session)
  const finalWh = unit().wh
  assert.ok(finalWh > active.wh)
  await operate(b, 'Toggle charger breaker', PlayerInputKind.Breaker)
  assert.equal(attempts.length, 2)
  assert.deepEqual(attempts[0], attempts[1])
  assert.ok(unit().breaker_open && unit().isolated)
  for (const page of tabs) {
    assert.equal((await state(page)).inspector.Status, 'Breaker open')
    await button(page, 'Close inspector')
    await button(page, 'Manage station')
    await button(page, 'Power controls')
  }
  for (const open of [true, false]) {
    const label = open ? 'Open main breaker' : 'Close main breaker'
    await shown(a, label, false)
    await operate(b, label, PlayerInputKind.MainBreaker)
    assert.equal(frame.sites[0].main_breaker_open, open)
    assert.equal(frame.sites[0].outlets[0].isolated, open)
    assert.ok(frame.sites[1].outlets.every(o => !o.isolated))
    assert.ok(unit().isolated && unit().breaker_open)
    assert.equal(unit().wh, finalWh)
    assert.equal(unit().receipts, 1)
    for (const tab of tabs) {
      const text = (await state(tab)).grid_limits
      assert.ok(text.includes('Main breaker   ' + (open ? 'Open' : 'Closed')), text)
    }
  }
  // Check the rendered ledger, including the observer's independent tab.
  // The report, meter, journal and balance must all describe the same sale.
  const sale = readReport(host.company).locations[0].chargers[1]
  assert.deepEqual(sale.charger, charger)
  assert.equal(sale.energy_wh, finalWh)
  assert.equal(sale.charging_revenue_cents, 3)
  assert.equal(frame.cash_cents, 100_000_000 + sale.charging_revenue_cents)
  for (const page of tabs) {
    await button(page, 'Close station panel')
    await key(page, 'l')
    await shown(page, 'Ledger Balances')
    const { ledger } = await state(page)
    assert.equal(ledger.Cash, '$1,000,000.03')
    assert.equal(ledger['0/Date'], '05/02')
    assert.equal(ledger['0/Description'], 'Charging session')
    assert.equal(ledger['0/Change'], '$0.03')
    assert.equal(ledger['0/Balance'], ledger.Cash)
    assert.equal(ledger['0/Postings'], 'Debit Cash  $0.03    ·    Credit Charging  $0.03')
    assert.equal(ledger['1/Description'], 'Opening balance')
    assert.equal(ledger['1/Balance'], '$1,000,000.00')
  }
  await tap(b, 'Ledger Balances')
  await b.waitForFunction(() => window.__kwtycoon_bridge.ledger?.Totals)
  const balances = (await state(b)).ledger
  assert.equal(balances['Assets:Cash'], balances.Cash)
  assert.equal(balances['Equity:Opening'], '$1,000,000.00')
  assert.equal(balances['Income:Charging'], '$0.03')
  assert.equal(balances.Totals, 'Balanced    ·    Debits $1,000,000.03    ·    Credits $1,000,000.03')
  assert.equal((await state(a)).ledger['0/Description'], 'Charging session')
  await key(a, 'Escape')
  await shown(a, 'Close ledger', false)
  await shown(b, 'Close ledger')
  await button(b, 'Close ledger')
  await shown(b, 'Close ledger', false)
  assert.deepEqual(errors, [])
})
