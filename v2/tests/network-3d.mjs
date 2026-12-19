// Two copies of the regular game with real observations. No server process,
// sockets or private host implementation. Playwright supplies static files.
import assert from 'node:assert/strict'
import { existsSync } from 'node:fs'
import { resolve, sep } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright'
import sharp from 'sharp'
import { loadGuest } from '../../tools/network/guest.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const assets = resolve(root, process.env.KWT_GAME_DIST ?? 'dist')
const guest = resolve(root, process.env.KWT_COMPANY_DIST ?? resolve(process.env.CARGO_TARGET_DIR ?? root + 'target', 'wasm-company'))
const url = 'http://game.test'
const state = page => page.evaluate(() => window.__kwtycoon_bridge)
const take = page => page.evaluate(() => JSON.parse(wasmBindings.networkTakeIntents() ?? 'null'))
const grant = (page, revision, owner, yours, requested_by = null, waiting = false) =>
  page.evaluate(c => wasmBindings.networkControl(JSON.stringify(c)), { revision, owner, yours, requested_by, waiting })
const paint = page => page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))
const button = (page, name) => click(page, 'Button_' + name)
const tap = (page, name) => click(page, 'Button_' + name, true)
const shown = (page, name, show = true) => page.waitForFunction(({ name, show }) => {
  const box = window.__kwtycoon_bridge?.elements['Button_' + name]
  return (box?.width > 0) === show
}, { name, show })

async function click(page, key, touch = false) {
  await page.bringToFront()
  try {
    await page.waitForFunction(k => window.__kwtycoon_bridge?.elements[k]?.width > 0, key)
  } catch (error) {
    const buttons = Object.entries((await state(page)).elements).filter(([, e]) => e.width > 0)
    throw new Error('Missing ' + key + ', visible ' + buttons.map(([k]) => k).join(', '), { cause: error })
  }
  await paint(page)
  const box = (await state(page)).elements[key]
  if (key.startsWith('Button_')) {
    const { width, height } = page.viewportSize()
    assert.ok(box.x >= 0 && box.x + box.width <= width && box.y >= 0 && box.y + box.height <= height,
      key + ' is clipped at ' + width + ' × ' + height + ' ' + JSON.stringify(box))
  }
  const x = box.x + box.width / 2
  const y = box.y + box.height / 2
  if (touch) {
    await page.touchscreen.tap(x, y)
    await paint(page)
    return
  }
  await page.mouse.move(x, y)
  await paint(page)
  await page.mouse.down()
  // Keep the press through a frame even on software WebGL.
  await paint(page)
  await page.mouse.up()
  await paint(page)
}

async function key(page, code) {
  await page.bringToFront()
  await page.keyboard.down(code)
  await paint(page)
  await page.keyboard.up(code)
  await paint(page)
}

// A button can receive a tap even when downsampling erases the entire
// plus or minus. Check for a visible stroke away from the rounded corners.
async function checkPriceSigns(page) {
  await page.bringToFront()
  await paint(page)
  const { elements } = await state(page)
  for (const name of ['Decrease EnergyPrice', 'Increase EnergyPrice']) {
    const { x, y, width, height } = elements['Button_' + name]
    const clip = { x: x + width / 6, y: y + height / 6, width: width * 2 / 3, height: height * 2 / 3 }
    const pixels = await sharp(await page.screenshot({ clip })).greyscale().raw().toBuffer()
    assert.ok(Math.max(...pixels) - Math.min(...pixels) > 25, name + ' has no visible sign')
  }
}

async function request(page, name, revision) {
  await button(page, name)
  const batch = await take(page)
  assert.equal(batch?.revision, revision, name + ' grant')
  assert.equal(batch.intents.length, 1, name + ' submitted more than once')
  assert.equal(batch.requests.length, batch.intents.length)
  assert.ok(Number.isSafeInteger(batch.requests[0]) && batch.requests[0] > 0)
  return { intent: batch.intents[0], id: batch.requests[0] }
}

async function intent(page, name, revision) {
  return (await request(page, name, revision)).intent
}

async function reply(page, id, outcome, expected = true) {
  const accepted = await page.evaluate(({ id, outcome }) =>
    wasmBindings.networkOutcome(id, JSON.stringify(outcome)), { id, outcome })
  assert.equal(accepted, expected)
  await paint(page)
}

const feedback = (page, text) => page.waitForFunction(text =>
  window.__kwtycoon_bridge?.feedback?.includes(text), text)

async function observe(page, snapshot, index = 0) {
  const site = snapshot.sites[index]
  await page.waitForFunction(({ id, kw, energy, day, seconds }) => {
    const b = window.__kwtycoon_bridge
    return b?.perspective && b.viewed_site_id === id && Math.abs(b.site_kw - kw) < 0.001 &&
      Math.abs(b.energy_kwh - energy) < 0.00001 && b.day_number === day &&
      Math.abs(b.game_time - seconds) < 0.01
  }, {
    id: site.id, kw: site.grid.vehicle_kw, energy: snapshot.delivered_wh / 1000,
    day: snapshot.clock.utc_day, seconds: site.local_seconds
  })
}

async function send(page, snapshot, resync = false, tick = snapshot.tick) {
  await page.evaluate(({ json, resync, tick }) => {
    wasmBindings.networkSnapshot(json, resync)
    wasmBindings.networkPresent(tick)
  }, { json: JSON.stringify(snapshot), resync, tick })
}

test('two game tabs share one network through handoff and mid-charge restore', { timeout: 480_000 }, async t => {
  const { freshGuest } = loadGuest(guest, 'wasm_company', 'GameCompany')
  const Trial = freshGuest()
  // Cross UTC New Year without crossing a local midnight at any site.
  const origin = Date.parse('2027-12-31T23:59:40Z')
  const offsets = [-43200, -28800, 19800, 36000]
  const sites = ['Express', 'Edison', 'FirstStreet', 'EightBay'].map((layout, i) => ({
    layout, site: i + 1, utc_offset_seconds: offsets[i], seed: 42, supervised: i === 0,
    traffic_profile: 'accelerated', random_faults: false, arrivals_until: i === 0 ? 30 : 0
  }))
  let network = Trial.live('local', origin, JSON.stringify(sites))
  const step = (n = 30) => {
    const frame = JSON.parse(network.advance(n))
    assert.equal(frame.clock.tick, frame.tick)
    assert.equal(Date.parse(frame.clock.utc), origin + Math.floor(frame.tick * 1000 / frame.clock.hz))
    return frame
  }
  const opening = step(1)
  let contact = step()
  while (!contact.sites[0].outlets[0].awaiting_admission && contact.tick < 1500) contact = step()
  assert.equal(contact.sites[0].visits['visit-00000'].stage, 'seated')

  const browser = await chromium.launch({
    args: ['--enable-webgl', '--mute-audio', '--disable-background-timer-throttling',
      '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows',
      ...(process.platform === 'darwin' ? ['--use-gl=angle', '--use-angle=metal', '--enable-gpu']
        : ['--enable-unsafe-swiftshader'])],
  })
  const ctx = await browser.newContext({ viewport: { width: 1600, height: 900 }, hasTouch: true, reducedMotion: 'reduce' })
  await ctx.route('**/*', route => {
    const request = new URL(route.request().url())
    if (request.origin !== url) return route.abort()
    const file = resolve(assets, request.pathname === '/' ? 'index.html' : '.' + decodeURIComponent(request.pathname))
    if (!file.startsWith(assets + sep) || !existsSync(file)) return route.fulfill({ status: 404 })
    return route.fulfill({ path: file })
  })
  const errors = []
  t.after(async () => {
    if (!t.passed) {
      for (const error of errors) t.diagnostic(error)
      for (const [i, page] of ctx.pages().entries()) {
        const last = await state(page).catch(() => null)
        if (last) t.diagnostic(JSON.stringify({ tab: i, state: last.app_state, feedback: last.feedback,
          notices: last.notices, buttons: Object.entries(last.elements ?? {})
            .filter(([key, box]) => key.startsWith('Button_') && box.width > 0).map(([key]) => key) }))
        if (process.env.KWT_HUD_CAPTURES) {
          await page.screenshot({ path: resolve(process.env.KWT_HUD_CAPTURES, 'failure-' + i + '.png'), timeout: 4000 }).catch(() => {})
        }
      }
    }
    await browser.close()
  })
  async function open(yours) {
    const p = await ctx.newPage()
    p.setDefaultTimeout(45_000)
    p.on('pageerror', e => errors.push(e.message))
    p.on('console', m => { if (/panicked|unreachable/.test(m.text())) errors.push(m.text()) })
    await p.goto(url + '/?network&mute=1', { waitUntil: 'domcontentloaded' })
    await p.waitForFunction(() => !!window.wasmBindings?.networkSnapshot)
    await send(p, opening, true)
    await grant(p, 1, 'A', yours)
    await p.waitForFunction(() => window.__kwtycoon_bridge?.app_state === 'Playing' &&
      document.getElementById('game-launch').hidden && performance.getEntriesByName('kw-station-drawn').length)
    await observe(p, opening)
    return p
  }
  const a = await open(true)
  const b = await open(false)
  // Resizing one tab should reflow the HUD without changing the other.
  // At half scale, the original image buttons lost both price signs.
  await b.setViewportSize({ width: 844, height: 450 })
  await paint(b)
  const tabs = [a, b]
  const pad = contact.sites[0].outlets[0].pad
  const inspect = async p => {
    await click(p, 'Cabinet_' + pad.join('_'))
    await shown(p, 'Close inspector')
    await shown(p, 'Garage · work on site', false)
    assert.equal(await take(p), null, 'inspection is local')
  }
  // These clients have the same subscription. Include every transition
  // since their last delivered picture, even across several step batches.
  function updates(previous, frame) {
    const transitions = JSON.parse(network.events_since(BigInt(previous.event_cursor)))
    assert.equal(transitions.after, previous.event_cursor)
    assert.equal(transitions.through, frame.event_cursor)
    return { ...frame, transitions }
  }
  async function sendBoth(frame) {
    for (const p of tabs) {
      await send(p, frame)
      await observe(p, frame)
    }
  }
  async function submit(p, name, revision, site = 1) {
    const { intent: { command }, id } = await request(p, name, revision)
    assert.equal(command.network_id, contact.network_id)
    assert.equal(command.site, site)
    assert.equal(command.installation, 0)
    if (command.action.kind === 'operate') {
      const outlet = contact.sites.find(s => s.id === site).outlets[command.action.input.outlet]
      assert.deepEqual(command.charger_id, outlet.charger_id)
    }
    const outcome = JSON.parse(network.execute(JSON.stringify(command)))
    assert.ok(['applied', 'pending'].includes(outcome.status), outcome.reason)
    await reply(p, id, outcome)
    if (name === 'Increase EnergyPrice') {
      await feedback(p, 'Price per kWh')
      await reply(p, id, outcome, false)
    }
    if (name === 'Admit visit') await feedback(p, 'Waiting for charging to start')
    return command.action
  }

  // A transient event only raises the bell once. Reading the history or
  // following the card to this exact contact is independent in each tab.
  await sendBoth(updates(opening, contact))
  for (const p of tabs) await p.waitForFunction(() => window.__kwtycoon_bridge.unread === 1)
  await button(a, 'Review visit')
  await shown(a, 'Admit visit')
  assert.equal((await state(a)).unread, 0)
  assert.equal((await state(b)).unread, 1)
  assert.equal(await take(a), null)
  await button(a, 'Close inspector')
  await tap(b, 'Notifications')
  await b.waitForFunction(() => window.__kwtycoon_bridge.unread === 0)
  await shown(b, 'Achievements')
  await key(b, 'Escape')
  assert.equal(await take(b), null)

  // Normal game drawers, in both tabs. Opening any of them is local.
  for (const page of tabs) {
    assert.equal((await state(page)).speed, 'RealTime')
    const select = page === b ? tap : button
    await select(page, 'Manage station')
    await shown(page, 'Garage')
    for (const name of ['Garage', 'Operations', 'Reports', 'Power controls', 'Running costs', 'Pricing']) {
      await select(page, name)
      await shown(page, 'Back to Manage')
      await paint(page)
      if (process.env.KWT_HUD_CAPTURES) {
        await page.screenshot({ path: resolve(process.env.KWT_HUD_CAPTURES, (page === a ? 'owner-' : 'observer-') + name + '.png') })
      }
      if (name === 'Garage') {
        const label = 'Inspect ' + contact.sites[0].property.cabinets[0].name
        await select(page, label)
        await shown(page, 'Close inspector')
        assert.equal(await take(page), null)
        await select(page, 'Close inspector')
        await select(page, 'Manage station')
        continue
      }
      if (name !== 'Pricing') await select(page, 'Back to Manage')
    }
    await shown(page, 'Increase EnergyPrice')
    await checkPriceSigns(page)
    assert.equal(await take(page), null)
  }
  await b.setViewportSize({ width: 844, height: 390 })
  await paint(b)
  await checkPriceSigns(b)
  await tap(b, 'Increase EnergyPrice')
  assert.equal(await take(b), null, 'an observer cannot change a price')
  await feedback(b, 'View only')
  const observerNotices = (await state(b)).notices
  // The host has a newer installation. No rollback or rejection should
  // affect another tab, or commit a price before a company observation.
  const stale = await request(a, 'Increase EnergyPrice', 1)
  const rejection = JSON.parse(network.execute(JSON.stringify({ ...stale.intent.command, installation: 99 })))
  assert.equal(rejection.status, 'rejected')
  await reply(a, stale.id, rejection)
  await feedback(a, rejection.reason)
  assert.ok((await state(a)).notices.includes('Price per kWh'))
  assert.deepEqual((await state(b)).notices, observerNotices, 'a rejection stays in the requesting tab')
  await reply(a, stale.id, rejection, false)
  const idleChange = await submit(a, 'Increase IdleFee', 1)
  assert.deepEqual(idleChange, { kind: 'strategy', control: 'IdleFee', decrease: false })
  const price = await submit(a, 'Increase EnergyPrice', 1)
  assert.deepEqual(price, { kind: 'strategy', control: 'EnergyPrice', decrease: false })
  const priced = updates(contact, step(1))
  assert.ok(Math.abs(priced.sites[0].price - contact.sites[0].price - 0.05) < 0.0001)
  assert.equal(priced.sites[1].price, contact.sites[1].price)
  assert.equal(priced.sites[0].property.strategy.idle_fee_min, 0.55)
  assert.equal(priced.sites[1].property.strategy.idle_fee_min, 0.50)
  await sendBoth(priced)
  // The same comparison is available to both players. Only the owner
  // gets the purchase action and neither tab can spend locally.
  const upgrade = 'Install Dynamic Pricing Engine'
  for (const page of tabs) {
    await button(page, 'Close station panel')
    await key(page, 'u')
    await button(page, 'Dynamic Pricing Engine')
    await shown(page, upgrade, page === a)
    assert.equal(await take(page), null)
  }
  const purchase = await submit(a, upgrade, 1)
  assert.deepEqual(purchase, { kind: 'upgrade', id: 'DynamicPricing' })
  assert.equal((await state(a)).cash, priced.company.game.cash)
  const upgraded = updates(priced, step(1))
  assert.equal(upgraded.sites[0].property.upgrades.has_dynamic_pricing, true)
  assert.equal(upgraded.sites[1].property.upgrades.has_dynamic_pricing, false)
  assert.equal(upgraded.cash_cents, priced.cash_cents - 1_500_000)
  await sendBoth(upgraded)
  for (const page of tabs) {
    await page.waitForFunction(cash => window.__kwtycoon_bridge.cash === cash, upgraded.company.game.cash)
    await shown(page, upgrade, false)
    await key(page, 'Escape')
    await key(page, 'Escape')
    await inspect(page)
  }
  await button(b, 'Send hero')
  assert.equal(await take(b), null, 'the observer cannot direct the hero')
  await shown(b, 'Admit visit', false)
  const admit = await submit(a, 'Admit visit', 1)
  assert.deepEqual(admit.input, { kind: 'admission', outlet: 0, visit: 'visit-00000', attempt: 1, allow: true })
  const start = updates(upgraded, step())
  assert.ok(start.sites[0].outlets[0].kw > 60)
  await sendBoth(start)
  await feedback(a, 'Charging started')
  await shown(a, 'Admit visit', false)
  await shown(b, 'Limit to 60 kW', false)
  const cap = await submit(a, 'Limit to 60 kW', 1)
  assert.equal(cap.input.kw, 60)
  const capped = updates(start, step(15))
  assert.deepEqual(capped.sites[0].outlets[0].contact, start.sites[0].outlets[0].contact)
  assert.ok(capped.transitions.events.some(e => e.event.limit_changed))
  assert.equal(capped.sites[0].outlets[0].kw, 60)
  for (const p of tabs) {
    await send(p, capped, false, start.tick + 7.5)
    await paint(p)
    await observe(p, start)
    await p.evaluate(tick => wasmBindings.networkPresent(tick), capped.tick)
    await observe(p, capped)
  }
  // A spectator can use the meter, camera and picker independently.
  await button(b, 'Meter view')
  await button(b, 'Meter view')
  await button(b, 'Close inspector')
  // The ordinary game menu is local to the tab. The company and projections
  // continue to advance, even while help is in front of the station.
  await tap(b, 'Menu')
  await shown(b, 'Back to station')
  for (const name of ['Company menu', 'Start a new game', 'Save game', 'Resume']) {
    await shown(b, name, false)
  }
  for (const [name, field, presses] of [['Audio', 'sound', 2], ['Music', 'music', 3], ['Units', 'units', 2]]) {
    const before = (await state(b))[field]
    const other = (await state(a))[field]
    await button(b, name)
    assert.notEqual((await state(b))[field], before, name + ' updates the current tab')
    assert.equal((await state(a))[field], other, name + ' leaves the other tab alone')
    for (let i = 1; i < presses; i++) await button(b, name)
    assert.equal((await state(b))[field], before)
  }
  await tap(b, 'Controls')
  await shown(b, 'Back')
  const playing = updates(capped, step(15))
  assert.ok(playing.sites[0].outlets[0].wh > capped.sites[0].outlets[0].wh)
  await sendBoth(playing)
  for (const code of ['1', 'h', 'l', 'u', 'Space']) await key(b, code)
  await shown(b, 'Back')
  const behind = await state(b)
  assert.equal(behind.speed, 'RealTime')
  assert.equal(behind.selected_build_tool, null)
  assert.equal(await take(b), null, 'a menu cannot issue a station order')
  await key(b, 'Escape')
  await shown(b, 'Back to station')
  await tap(b, 'Back to station')
  await shown(b, 'Back to station', false)
  await b.setViewportSize(a.viewportSize())
  await paint(b)
  await button(b, 'Camera')
  await button(b, 'Fit station')
  await button(b, 'Follow')
  await button(b, 'Next')
  await button(b, 'Stop')
  async function visit(index) {
    await button(b, 'Choose station')
    await click(b, 'VisitSite_' + playing.sites[index].id)
    await observe(b, playing, index)
    assert.equal((await state(a)).viewed_site_id, 1)
    assert.equal(await take(b), null, 'switching tabs or stations is local')
  }
  await visit(1)
  assert.deepEqual(await intent(b, 'Network control', 1), { control: 'request' })
  await grant(a, 2, 'A', true, 'B')
  await grant(b, 2, 'A', false, 'B', true)
  await button(b, 'Menu')
  await shown(b, 'Back to station')
  assert.deepEqual(await intent(a, 'Network control', 2), { control: 'handoff' })
  await grant(a, 3, 'B', false)
  await grant(b, 3, 'B', true)
  await shown(b, 'Back to station')
  await key(b, 'h')
  assert.equal(await take(b), null, 'the new controller cannot act through an open menu')
  await key(b, 'Escape')
  await shown(b, 'Back to station', false)
  await shown(a, 'Release control', false)
  await shown(a, 'Lower cap', false)
  await shown(b, 'Release control')
  assert.equal((await submit(b, 'Change traffic', 3, 2)).kind, 'traffic')
  await visit(2)
  await visit(3)
  await click(b, 'Cabinet_' + playing.sites[3].outlets[0].pad.join('_'))
  const guard = await submit(b, 'Send hero', 3, 4)
  assert.deepEqual(guard, { kind: 'hero', order: { order: 'guard', outlet: 0 } })
  await button(b, 'Close inspector')
  await visit(0)
  await inspect(b)
  const limit = await submit(b, 'Lower cap', 3)
  assert.equal(limit.input.kw, 50)
  const checkpoint = network.checkpoint()
  network.free()
  network = freshGuest().restore(checkpoint)
  const resumed = step()
  assert.equal(opening.clock.utc_day, 1)
  assert.equal(resumed.clock.utc_day, 2)
  const outlet = resumed.sites[0].outlets[0]
  assert.equal(outlet.kw, 50)
  assert.equal(outlet.attempt, 1)
  assert.deepEqual(outlet.contact, playing.sites[0].outlets[0].contact)
  assert.ok(outlet.wh > playing.sites[0].outlets[0].wh)
  assert.equal(resumed.sites[0].price, priced.sites[0].price)
  assert.equal(resumed.sites[0].property.upgrades.has_dynamic_pricing, true)
  assert.notDeepEqual(resumed.sites[3].property.hero, playing.sites[3].property.hero)
  for (const p of tabs) {
    await p.evaluate(() => wasmBindings.networkDisconnect())
    await paint(p)
    assert.equal(await take(p), null)
    await send(p, resumed, true)
    await shown(p, 'Release control', false)
    await grant(p, 4, 'B', p === b)
    await observe(p, resumed)
  }
  const left = await state(a)
  const right = await state(b)
  assert.equal(left.active_kwh, right.active_kwh)
  assert.equal(left.active_sessions, 1)
  assert.equal(left.site_kw, 50)
  await paint(b)
  assert.equal((await state(b)).active_kwh, left.active_kwh)

  // The host can impose another ceiling on this charger. The shared HUD
  // edits only the operator setting, including while it is less restrictive.
  function externalLimit(kw) {
    const operation = { kind: 'constraint', charger: outlet.charger_id, source: 'test-host', kw }
    const command = JSON.stringify({ type: 'operate', network_id: resumed.network_id, operation })
    assert.equal(JSON.parse(network.operate(command)).status, 'applied')
  }
  externalLimit(40)
  const constrained = updates(resumed, step(3))
  assert.equal(constrained.sites[0].outlets[0].kw, 40)
  await sendBoth(constrained)
  if (!(await state(b)).elements['Button_Close inspector']) await inspect(b)
  assert.equal((await submit(b, 'Raise cap', 4)).input.kw, 60)
  const raised = updates(constrained, step(3))
  assert.equal(raised.sites[0].outlets[0].constraints.operator.kw, 60)
  assert.equal(raised.sites[0].outlets[0].kw, 40)
  await sendBoth(raised)
  assert.equal((await submit(b, 'Clear cap', 4)).input.kw, null)
  const cleared = updates(raised, step(3))
  assert.equal(cleared.sites[0].outlets[0].constraints.operator, undefined)
  assert.equal(cleared.sites[0].outlets[0].kw, 40)
  await sendBoth(cleared)
  await shown(b, 'Clear cap', false)
  await shown(b, 'Raise cap', false)
  externalLimit(null)
  const uncapped = updates(cleared, step(3))
  assert.ok(uncapped.sites[0].outlets[0].kw > 60)
  assert.deepEqual(uncapped.sites[0].outlets[0].contact, outlet.contact)
  await sendBoth(uncapped)
  assert.deepEqual(await intent(b, 'Release control', 4), { control: 'release' })
  for (const p of tabs) {
    await grant(p, 5, null, false)
    await shown(p, 'Network control')
    await shown(p, 'Release control', false)
    assert.equal(await take(p), null)
  }
  let complete = uncapped
  while (!complete.sites[0].outlets[0].receipts && complete.tick < 3600) complete = step()
  assert.equal(complete.company.game.sessions_completed, 1)
  assert.equal(complete.sites[0].outlets[0].receipts, 1)
  await sendBoth(updates(uncapped, complete))
  const idle = complete.sites[0].property.cabinets[0].idle
  assert.equal(idle.per_minute, 0.55)
  assert.equal(idle.end, null, 'the completed visit still occupies the plug')
  // Save again after the meter has closed. There must be one fee on
  // unplug, even if no tab controls the network during the handoff.
  const twin = freshGuest().restore(network.checkpoint())
  let leftSite = complete
  while (leftSite.sites[0].property.cabinets[0].idle.end == null && leftSite.tick < complete.tick + 600) {
    leftSite = step(30)
    assert.deepEqual(JSON.parse(twin.advance(30)), leftSite)
  }
  twin.free()
  const released = leftSite.sites[0].property.cabinets[0].idle
  const feeCents = Math.round((released.end - idle.start) * 55 / 60)
  assert.ok(feeCents > 0)
  assert.equal(leftSite.cash_cents, complete.cash_cents + feeCents)
  assert.equal(leftSite.company.game.sessions_completed, 1)
  assert.equal(leftSite.sites[0].outlets[0].receipts, 1)
  assert.equal(leftSite.delivered_wh, complete.delivered_wh)
  await sendBoth(updates(complete, leftSite))
  const final = step(30)
  assert.equal(final.cash_cents, leftSite.cash_cents)
  assert.equal(final.company.activity.filter(a => a.event.IdleFee).length, 1)
  await sendBoth(updates(leftSite, final))
  for (const p of tabs) assert.equal(await take(p), null)
  network.free()

  // A separate saved network has the same template at two sites. There is
  // no first-site fault and no customer visit to hide an operator action.
  network = freshGuest().live('service', origin, JSON.stringify(sites.slice(0, 2)))
  const charger = JSON.parse(network.equipment()).find(c => c.id.location === 2).id
  network.configure_scenario(JSON.stringify({
    faults: [{ tick: 1, charger, fault: 'ground_fault' }],
    technician: { available_from: 1, available_until: 9000, travel_ticks: 90, repair_ticks: 90 },
  }))
  const detect = { network_id: 'service', site: 2, installation: 0, action: { kind: 'upgrade', id: 'OemDetect' } }
  assert.equal(JSON.parse(network.execute(JSON.stringify(detect))).status, 'applied')
  let incident = step()
  for (let i = 0; i < 15 && !incident.sites[1].outlets[0].fault_reported; i++) incident = step()
  const second = incident.sites[1]
  assert.ok(second.outlets[0].fault_reported)
  const row = 'Inspect ' + second.property.cabinets[0].name + ' at ' + second.name + ' #' + second.id
  for (const p of tabs) {
    await send(p, incident, true)
    await grant(p, 6, 'A', p === a)
    await observe(p, incident)
    await paint(p)
    assert.equal((await state(p)).unread, 0, 'joining an incident restores history without replay')
    await button(p, 'Manage station')
    await button(p, 'Operations')
    await button(p, row)
    await observe(p, incident, 1)
    await shown(p, 'Close inspector')
    assert.equal(await take(p), null, 'following a cross-station fault is local')
  }
  await button(b, 'Dispatch technician')
  assert.equal(await take(b), null)
  const repair = await request(a, 'Dispatch technician', 6)
  assert.deepEqual(repair.intent.command.charger_id, charger)
  assert.equal(repair.intent.command.action.incident, second.incidents[0])
  const booked = JSON.parse(network.execute(JSON.stringify(repair.intent.command)))
  assert.equal(booked.status, 'pending')
  await reply(a, repair.id, booked)
  await feedback(a, 'Service requested')
  const enRoute = updates(incident, step())
  assert.ok(Object.values(enRoute.calendar.orders).some(job => job.status === 'Travelling'))
  for (const p of tabs) {
    await send(p, enRoute)
    await observe(p, enRoute, 1)
  }
  let repaired = enRoute
  while (repaired.tick < 6000 && !Object.values(repaired.calendar.orders).some(job => job.status === 'Resolved')) {
    repaired = step()
  }
  assert.equal(repaired.sites[1].outlets[0].active_fault, null)
  assert.equal(Object.keys(repaired.calendar.orders).length, 1)
  for (const p of tabs) {
    await send(p, updates(enRoute, repaired))
    await observe(p, repaired, 1)
    assert.equal(await take(p), null)
  }
  await feedback(a, 'Repair complete')
  assert.deepEqual(errors, [])
  network.free()
})
