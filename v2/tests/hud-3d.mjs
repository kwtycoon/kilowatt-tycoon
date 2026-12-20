// Exercise the same station through the game, not custom test controls.
import assert from 'node:assert/strict'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { test } from 'node:test'
import { button, click, feedback, key, mesa, paint, shown, state, tap } from './game-page.mjs'
import { installedCompany } from './installed-company.mjs'

const pad = [6, 5]
const cabinet = 'Cabinet_' + pad.join('_')
const copies = page => page.evaluate(() => ['a', 'b'].map(k => localStorage.getItem('kwtycoon.company.' + k)))
const visible = (b, name) => !!b.elements['Button_' + name]?.width

// Refit the network starter to match the saved solo cabinet and parking
// geometry. Both views use Doc and a 500 kVA transformer at the entrance.
function matchFirstStreet(app) {
  const site = app.step().sites[0]
  const build = (tool, tile) => app.arrange({ kind: 'build', tool, tile, kit: { finish: 0, swivel: false } })
  for (const charger of site.outlets) build('Sell', charger.pad)
  const lot = build('ChargerL2', pad).sites[0]
  assert.equal(lot.name, 'First Street Station')
  assert.equal(lot.property.hero.kind, 'Raccoon')
  assert.deepEqual(lot.property.transformers.map(t => [t.grid_pos, t.rating_kva]), [[[13, 1], 500]])
  assert.deepEqual(lot.outlets.map(c => c.pad), [pad])
  assert.equal(lot.property.cabinets[0].max_power_kw, 11.5)
}

async function capture(page, role, panel) {
  const output = process.env.KWT_HUD_CAPTURES
  if (!output) return
  const { width, height } = page.viewportSize()
  await mkdir(output, { recursive: true })
  await page.screenshot({ path: join(output, [role, width + 'x' + height, panel].join('-') + '.png') })
}

async function route(app, page, role) {
  const solo = role === 'solo'
  const observer = role === 'observer'
  const select = observer ? tap : button
  await shown(page, 'Find hero')
  const opening = await state(page)
  assert.deepEqual(Object.keys(opening.elements).filter(k => k.startsWith('Cabinet_')), [cabinet])
  assert.equal(opening.drivers, 0)
  for (const name of ['Hero', 'Camera', 'Follow', 'Manage station', 'Notifications', 'Menu',
    'Open ledger', 'Choose station', 'Station operations']) assert.ok(visible(opening, name), role + ' ' + name)
  assert.equal(visible(opening, 'Network owner'), !solo)
  assert.equal(visible(opening, 'Release control'), role === 'controller')
  for (const name of ['StartDayButton', 'SpeedButton_Fast', 'SpeedButton_Normal']) {
    assert.equal(!!opening.elements[name]?.width, solo, role + ' ' + name)
  }
  await capture(page, role, 'dock')
  if (solo) {
    await click(page, 'SpeedButton_Fast')
    assert.equal((await state(page)).speed, 'Fast')
  }
  await key(page, 'Space')
  assert.equal((await state(page)).speed, solo ? 'Paused' : 'RealTime')
  if (solo) {
    await key(page, 'Space')
    await click(page, 'SpeedButton_Normal')
    assert.equal((await state(page)).speed, 'Normal')
  }

  await select(page, 'Hero')
  await shown(page, 'Cancel   Esc')
  await key(page, 'Escape')
  await shown(page, 'Cancel   Esc', false)
  await shown(page, 'Find hero')
  await click(page, cabinet, observer)
  await shown(page, 'Close inspector')
  await capture(page, role, 'inspector')
  if (!solo) {
    await shown(page, 'Garage · work on site', false)
    await shown(page, 'Cable protection', false)
  }
  await select(page, 'Close inspector')
  await shown(page, 'Close inspector', false)
  await select(page, 'Manage station')
  for (const name of ['Garage', 'Operations', 'Reports', 'Power controls', 'Running costs', 'Pricing']) {
    await shown(page, name)
  }
  await select(page, 'Reports')
  await shown(page, 'Back to Manage')
  await select(page, 'Back to Manage')
  await shown(page, 'Close Manage')
  await key(page, 'Escape')
  await shown(page, 'Close Manage', false)
  await select(page, 'Notifications')
  await shown(page, 'Achievements')
  await capture(page, role, 'bell')
  await key(page, 'Escape')
  await select(page, 'Open ledger')
  await shown(page, 'Ledger Balances')
  await key(page, 'Escape')
  await shown(page, 'Close ledger', false)
  await select(page, 'Menu')
  await shown(page, solo ? 'Resume' : 'Back to station')
  const menu = await state(page)
  assert.equal(menu.app_state, solo ? 'Paused' : 'Playing')
  for (const name of ['Company menu', 'Save now', 'Start a new game']) {
    assert.equal(visible(menu, name), solo, role + ' ' + name)
  }
  await capture(page, role, 'menu')
  await select(page, 'Controls')
  await shown(page, 'Back')
  await key(page, 'Escape')
  await shown(page, 'Controls')
  for (const [choice, field] of [['Units', 'units'], ['Audio', 'sound'], ['Music', 'music']]) {
    await select(page, choice)
    assert.notEqual((await state(page))[field], menu[field], choice)
  }
  if (solo) {
    assert.equal((await state(page)).game_time, menu.game_time)
    await select(page, 'Save now')
  } else {
    await app.advance(app.sdk.TICK_HZ)
    assert.ok((await state(page)).game_time > menu.game_time)
    await shown(page, 'Back to station')
  }
  await key(page, 'Escape')
  await shown(page, 'Controls', false)
  await shown(page, 'Manage station')
  const back = await state(page)
  assert.equal(back.app_state, 'Playing')
  assert.equal(back.cash, opening.cash)
  assert.equal(back.selected_build_tool, null)
  assert.deepEqual(app.writes, [], role + ' navigation changed the company')
}

test('saved solo, controller and observer navigate First Street and hand off during a press', {
  timeout: mesa ? 1_800_000 : 480_000,
}, async t => {
  const app = await installedCompany(t, { networkId: 'hud' })
  matchFirstStreet(app)
  const solo = await app.solo()
  await key(solo, 'Digit5')
  await click(solo, 'BuildTarget_13_1', true)
  await solo.waitForFunction(() => window.__kwtycoon_bridge.cash === 947000)
  await key(solo, 'Escape')
  await shown(solo, 'Close station panel')
  await key(solo, 'Escape')
  await shown(solo, 'Close station panel', false)
  await route(app, solo, 'solo')
  const saves = await copies(solo)
  assert.ok(saves[0] && saves[1], 'Save now must keep a previous copy')
  await solo.close()
  t.diagnostic('solo route passed')

  const a = await app.join()
  await route(app, a, 'controller')
  const before = await state(a)
  t.diagnostic('controller route passed')
  const b = await app.join()
  await b.setViewportSize({ width: 844, height: 450 })
  await paint(b)
  await route(app, b, 'observer')
  const after = await state(a)
  for (const key of ['units', 'music', 'sound', 'viewed_site_id']) assert.equal(after[key], before[key])
  t.diagnostic('observer route passed')

  await button(a, 'Choose station')
  await click(a, 'VisitSite_41')
  await a.waitForFunction(() => window.__kwtycoon_bridge.viewed_site_id === 41)
  assert.equal((await state(b)).viewed_site_id, app.frame.sites[0].id)
  await tap(b, 'Network control')
  await shown(a, 'Network control')
  await tap(b, 'Manage station')
  await tap(b, 'Pricing')
  await shown(b, 'Increase EnergyPrice')
  const rect = (await state(b)).elements['Button_Increase EnergyPrice']
  await b.mouse.move(rect.x + rect.width / 2, rect.y + rect.height / 2)
  await paint(b)
  await b.mouse.down()
  await feedback(b, 'View only')
  await button(a, 'Network control')
  await shown(b, 'Release control')
  await b.mouse.up()
  await paint(b)
  const prices = app.frame.sites.map(s => s.price)
  await app.advance(app.sdk.TICK_HZ)
  assert.deepEqual(app.frame.sites.map(s => s.price), prices)
  assert.deepEqual(app.writes, [], 'a held observer press cannot become a purchase or edit')
  assert.deepEqual(await copies(b), saves, 'connected tabs must leave solo saves alone')
  app.check()
})
