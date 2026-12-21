// Shared fixture for the regular game and a deterministic host clock.
// Install the archive for production checks, or load the development guest.
import assert from 'node:assert/strict'
import { existsSync } from 'node:fs'
import { resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { gameContext, mesa, state, paint, button, click, shown } from './game-page.mjs'
import { installedBindings } from './installed-host.mjs'
import { loadGuest } from '../../tools/network/guest.mjs'

// Small top-ups start just below the 80% target. This bus still accepts
// 138 kW there, so the cabinet controls the rate for the whole visit.
export const CCS1_BUS = Object.freeze({ vehicle: 'bus', model: 'BYD K9', inlet: 'Ccs1' })

export const near = (actual, expected, tolerance) =>
  assert.ok(Math.abs(actual - expected) < tolerance, actual + ' vs ' + expected)

const root = fileURLToPath(new URL('../../', import.meta.url))
const assets = resolve(root, process.env.KWT_GAME_DIST ?? 'dist')
const guest = resolve(root, process.env.KWT_COMPANY_DIST ?? resolve(process.env.CARGO_TARGET_DIR ?? root + 'target', 'wasm-company'))
const url = 'http://game.test'
const take = page => page.evaluate(() => JSON.parse(wasmBindings.networkTakeIntents() ?? 'null'))
const grant = (page, revision, owner, yours, requested_by = null, waiting = false) =>
  page.evaluate(c => wasmBindings.networkControl(JSON.stringify(c)), { revision, owner, yours, requested_by, waiting })

async function request(page, name, revision) {
  await button(page, name)
  const batch = await take(page)
  assert.equal(batch?.revision, revision, name + ' grant')
  assert.equal(batch.requests.length, 1, name + ' submitted more than once')
  const entry = batch.requests[0]
  assert.ok(Number.isSafeInteger(entry.id) && entry.id > 0)
  assert.ok(entry.intent)
  return entry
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

async function observe(page, snapshot, index = 0) {
  const site = snapshot.sites[index]
  // The meter is f64 Wh. GameState and the bridge serialize f32 kWh with
  // the shortest round-trip decimal. Beyond 128 kWh its distance from the
  // meter can exceed 0.00001 kWh. Compare exactly at the HUD precision.
  const expected = {
    id: site.id, kw: site.grid.vehicle_kw, energy: Math.fround(snapshot.delivered_wh / 1000),
    day: snapshot.clock.utc_day, seconds: site.local_seconds
  }
  try {
    await page.waitForFunction(({ id, kw, energy, day, seconds }) => {
      const b = window.__kwtycoon_bridge
      return b?.perspective && b.viewed_site_id === id && Math.abs(b.site_kw - kw) < 0.001 &&
        Math.fround(b.energy_kwh) === energy && b.day_number === day &&
        Math.abs(b.game_time - seconds) < 0.01
    }, expected)
  } catch (cause) {
    const b = await state(page).catch(() => null)
    const actual = b && {
      id: b.viewed_site_id, kw: b.site_kw, energy: b.energy_kwh,
      day: b.day_number, seconds: b.game_time, perspective: b.perspective,
    }
    throw new Error('HUD mismatch ' + JSON.stringify({ tick: snapshot.tick, expected, actual }), { cause })
  }
}

async function send(page, snapshot, resync = false, tick = snapshot.tick) {
  await page.evaluate(({ json, resync, tick }) => {
    wasmBindings.networkSnapshot(json, resync)
    wasmBindings.networkPresent(tick)
  }, { json: JSON.stringify(snapshot), resync, tick })
}

function bindingsLoader(t) {
  if (process.env.KWT_HOST_ARCHIVE) return installedBindings(t, root)
  const { freshGuest } = loadGuest(guest, 'wasm_company', 'GameCompany')
  return () => ({ GameCompany: freshGuest() })
}

function companyLoader(t) {
  const fresh = bindingsLoader(t)
  return async () => (await fresh()).GameCompany
}

async function gameTabs(t, opening, { observer = true, viewport = { width: 1600, height: 900 } } = {}) {
  const errors = []
  const ctx = await gameContext(t, {
    viewport, hasTouch: true, reducedMotion: 'reduce',
  }, async ctx => {
    for (const error of errors) t.diagnostic(error)
    for (const [i, page] of ctx.pages().entries()) {
      const last = await state(page).catch(() => null)
      if (last) t.diagnostic(JSON.stringify({ tab: i, state: last.app_state, feedback: last.feedback,
        notices: last.notices, inspector: last.inspector, buttons: Object.entries(last.elements ?? {})
          .filter(([key, box]) => key.startsWith('Button_') && box.width > 0).map(([key]) => key) }))
      if (process.env.KWT_HUD_CAPTURES) {
        await page.screenshot({ path: resolve(process.env.KWT_HUD_CAPTURES, 'failure-' + i + '.png'), timeout: 4000 }).catch(() => {})
      }
    }
  })
  await ctx.route('**/*', route => {
    const request = new URL(route.request().url())
    if (request.origin !== url) return route.abort()
    const file = resolve(assets, request.pathname === '/' ? 'index.html' : '.' + decodeURIComponent(request.pathname))
    if (!file.startsWith(assets + sep) || !existsSync(file)) return route.fulfill({ status: 404 })
    return route.fulfill({ path: file })
  })
  async function open(yours, initial = opening) {
    const p = await ctx.newPage()
    p.setDefaultTimeout(mesa ? 150_000 : 45_000)
    p.on('pageerror', e => errors.push(e.message))
    p.on('console', m => { if (/panicked|unreachable|Tried inserting the resource/.test(m.text())) errors.push(m.text()) })
    await p.goto(url + '/?network&mute=1', { waitUntil: 'domcontentloaded' })
    await p.waitForFunction(() => !!window.wasmBindings?.networkSnapshot)
    await send(p, initial, true)
    await grant(p, 1, 'A', yours)
    await p.waitForFunction(() => window.__kwtycoon_bridge?.app_state === 'Playing' &&
      document.getElementById('game-launch').hidden && performance.getEntriesByName('kw-station-drawn').length)
    await observe(p, initial)
    return p
  }
  const a = await open(true)
  const b = observer ? await open(false) : null
  return { a, b, tabs: b ? [a, b] : [a], errors, open }
}

async function inspectCabinet(page, pad) {
  await click(page, 'Cabinet_' + pad.join('_'))
  await shown(page, 'Close inspector')
  await shown(page, 'Garage · work on site', false)
  await shown(page, 'Cable protection', false)
  assert.equal(await take(page), null, 'inspection is local')
}

function withEvents(network, previous, frame) {
  const transitions = JSON.parse(network.events_since(BigInt(previous.event_cursor)))
  assert.equal(transitions.after, previous.event_cursor)
  assert.equal(transitions.through, frame.event_cursor)
  return { ...frame, transitions }
}

export { bindingsLoader, companyLoader, gameTabs, grant, inspectCabinet, intent, observe, reply, request, send, take, withEvents }
