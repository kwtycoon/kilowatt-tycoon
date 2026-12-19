// Sustained play of the release bundle. Run via check_game.py --soak so
// the deployed launcher, Wasm runtime and installed archive are verified.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs'
import { test } from 'node:test'
import { setTimeout as delay } from 'node:timers/promises'
import { button, click, mesa } from './game-page.mjs'
import {
  companyLoader, gameTabs, inspectCabinet, observe, reply, request, send, take,
} from './company-page.mjs'

const minutes = Number(process.env.KWT_SOAK_MINUTES)
assert.ok(Number.isSafeInteger(minutes) && minutes >= 5 && minutes <= 120 && minutes % 5 === 0)
const rounds = minutes / 5
const hz = 30
const shift = 300 * hz
const startTime = Date.parse('2027-05-03T08:30:00Z')
const sites = [1, 2].map(site => ({
  site, layout: 'Express', seed: 42, supervised: false, random_faults: false,
  utc_offset_seconds: 0, arrivals_until: 0,
}))

function scenario(equipment, count) {
  const faults = []
  const arrivals = []
  for (let i = 0; i < count; i++) {
    const site = 1 + i % 2
    const charger = equipment.find(c => c.id.location === site && c.id.serial === 1).id
    faults.push({ tick: i * shift + 1, charger, fault: 'ground_fault' })
    for (const offset of [2, shift / 2]) {
      for (const location of [1, 2]) arrivals.push({
        tick: i * shift + offset, location, visit: 'car-' + location + '-' + i + '-' + offset,
        energy_kwh: 2, patience: 'high', vehicle: 'sedan', inlet: 'Ccs1',
      })
    }
  }
  return {
    faults, arrivals,
    technician: { available_from: 1, available_until: (count + 1) * shift, travel_ticks: 150, repair_ticks: 600 },
  }
}

function start(Company, count) {
  const host = Company.live('soak', startTime, JSON.stringify(sites))
  host.configure_scenario(JSON.stringify(scenario(JSON.parse(host.equipment()), count)))
  for (const { site } of sites) {
    const upgraded = JSON.parse(host.execute(JSON.stringify({
      network_id: 'soak', site, installation: 0, action: { kind: 'upgrade', id: 'OemDetect' },
    })))
    assert.equal(upgraded.status, 'applied', upgraded.reason)
  }
  return host
}

// The game is measured separately from the Node host. On Linux sample
// proportional resident memory across the browser process tree so shared
// pages are counted proportionally. Other OSes retain host and JS readings.
function browserMemory() {
  if (process.platform !== 'linux') return null
  let kib = 0
  const descendants = new Set([process.pid])
  for (const id of descendants) {
    try {
      const children = readFileSync('/proc/' + id + '/task/' + id + '/children', 'utf8')
      for (const child of children.trim().split(/\s+/)) if (child) descendants.add(Number(child))
      if (id === process.pid) continue
      const maps = readFileSync('/proc/' + id + '/smaps_rollup', 'utf8')
      kib += Number(/^Pss:\s+(\d+)/m.exec(maps)[1])
    } catch (e) {
      if (e.code === 'EACCES' || e.code === 'EPERM') return null
      if (!['ENOENT', 'ESRCH'].includes(e.code)) throw e
    }
  }
  return kib ? Math.round(kib / 1024) : null
}

function measureFrames() {
  let previous = performance.now()
  const deltas = []
  function frame(now) {
    if (now > previous) deltas.push(now - previous)
    previous = now
    requestAnimationFrame(frame)
  }
  requestAnimationFrame(frame)
  const gl = document.querySelector('canvas').getContext('webgl2')
  const ext = gl?.getExtension('WEBGL_debug_renderer_info')
  const renderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : null
  return () => {
    const sorted = deltas.splice(0).sort((a, b) => a - b)
    return {
      renderer, frames: sorted.length, width: innerWidth, height: innerHeight,
      p95_ms: sorted[Math.ceil(sorted.length * 0.95) - 1], worst_ms: sorted.at(-1),
      js_heap_bytes: performance.memory?.usedJSHeapSize,
    }
  }
}

test('sustained station changes, repairs, metering and recovery', {
  timeout: (minutes + 30) * 60_000,
}, async t => {
  assert.ok(process.env.KWT_HOST_ARCHIVE && process.env.KWT_SOAK_REPORT)
  const output = process.env.KWT_SOAK_REPORT
  writeFileSync(output, '')
  const log = sample => {
    const json = JSON.stringify(sample)
    appendFileSync(output, json + '\n')
    console.log(json)
  }
  const Company = await companyLoader(t)()
  let host = start(Company, rounds)
  t.after(() => host.free())
  let cursor = 0
  const sessions = new Set()
  let measured = 0
  function step(ticks) {
    for (; ticks > 0; ticks -= hz) host.step(Math.min(hz, ticks))
    const f = JSON.parse(host.snapshot_since(BigInt(cursor)))
    assert.equal(f.transitions.after, cursor)
    for (const { sequence, event } of f.transitions.events) {
      assert.equal(sequence, ++cursor)
      if (event.charging_stopped) {
        const { reading, interrupted } = event.charging_stopped
        assert.equal(interrupted, false)
        const key = JSON.stringify(reading.session)
        assert.ok(!sessions.has(key), 'duplicate receipt ' + key)
        sessions.add(key)
        measured += reading.energy_wh
      }
    }
    assert.equal(f.event_cursor, cursor)
    return f
  }

  let frame = step(390)
  const { a: page, errors } = await gameTabs(t, frame, { observer: false })
  const monitor = await page.evaluateHandle(measureFrames)
  const initialCash = frame.cash_cents
  const started = performance.now()
  const elapsed = () => performance.now() - started
  log({
    minutes, rounds, mesa, startTime, sites, browser: page.context().browser().version(),
    host_sha256: createHash('sha256').update(readFileSync(process.env.KWT_HOST_ARCHIVE)).digest('hex'),
  })
  async function sample() {
    const timings = await monitor.evaluate(read => read())
    assert.ok(timings.frames > 0, 'stopped rendering')
    log({
      seconds: Math.round(elapsed() / 1000), tick: frame.tick, ...timings,
      browser_pss_mib: browserMemory(), host_rss_mib: Math.round(process.memoryUsage().rss / 2 ** 20),
      delivered_wh: frame.delivered_wh, receipts: sessions.size, cash_cents: frame.cash_cents,
      orders: Object.keys(frame.calendar.orders).length,
    })
  }

  let site = 1
  let sampled = 0
  async function playTo(tick) {
    while (frame.tick < tick) {
      // Pull observations at two-second intervals. Catch up in bounded
      // batches after UI input without skipping a single simulation tick.
      const next = Math.min(tick, frame.tick + 2 * hz)
      const wait = next * 1000 / hz - elapsed()
      if (wait > 0) await delay(wait)
      const due = Math.max(next, Math.floor(elapsed() * hz / 1000))
      frame = step(Math.min(tick, frame.tick + 15 * hz, due) - frame.tick)
      await send(page, frame)
      await observe(page, frame, site - 1)
      assert.deepEqual(errors, [])
      if (frame.tick - sampled >= hz * 60 || frame.tick === rounds * shift) {
        sampled = frame.tick
        await sample()
      }
    }
  }

  for (let i = 0; i < rounds; i++) {
    const index = i % 2
    await playTo(i * shift + 390)
    if (i) {
      site = index + 1
      await button(page, 'Choose station')
      await click(page, 'VisitSite_' + site)
      await observe(page, frame, index)
    }
    const s = frame.sites[index]
    const unit = s.outlets[0]
    assert.equal(unit.active_fault, 'ground_fault')
    assert.ok(unit.fault_reported)
    await inspectCabinet(page, unit.pad)
    const { id, intent: { command } } = await request(page, 'Dispatch technician', 1)
    assert.deepEqual(command.charger_id, unit.charger_id)
    assert.equal(command.action.incident, s.incidents[0])
    const result = JSON.parse(host.execute(JSON.stringify(command)))
    assert.equal(result.status, 'pending', result.reason)
    await reply(page, id, result)
    await button(page, 'Close inspector')
    assert.equal(await take(page), null)
    await playTo((i + 1) * shift)

    const totals = JSON.parse(host.business_report())
    const orders = Object.values(frame.calendar.orders)
    assert.equal(orders.length, i + 1)
    assert.ok(orders.every(o => o.status === 'Resolved' && o.attempt === 1))
    const charges = orders.reduce((sum, o) => sum + o.invoice_cents, 0)
    assert.equal(charges, (i + 1) * 20_104)
    assert.equal(charges, totals.repair_cost_cents)
    const receipts = 4 * (i + 1)
    assert.equal(sessions.size, receipts)
    assert.equal(totals.locations.reduce((n, s) => n + s.arrivals, 0), receipts)
    assert.equal(measured, receipts * 2000)
    assert.equal(frame.delivered_wh, measured)
    const sales = totals.locations.flatMap(s => s.chargers).reduce((n, c) => n + c.charging_revenue_cents, 0)
    assert.equal(sales, receipts * 90)
    const ledger = frame.company.game.ledger
    // Each car pays $0.90 for 2 kWh plus $0.02 during connector release.
    assert.equal(Math.round(Number(ledger.cache_gross_revenue) * 100), receipts * 92)
    assert.equal(frame.cash_cents, initialCash + receipts * 92 - charges)
    assert.equal(Math.round(Number(ledger.cache_cash) * 100), frame.cash_cents)
    const saved = host.checkpoint()
    const restored = Company.restore(saved)
    host.free()
    host = restored
    assert.deepEqual(JSON.parse(host.business_report()), totals)
    const recovered = JSON.parse(host.snapshot_since(BigInt(cursor)))
    assert.equal(recovered.event_cursor, cursor)
    assert.equal(recovered.cash_cents, frame.cash_cents)
    assert.equal(recovered.delivered_wh, measured)
    assert.deepEqual(recovered.calendar, frame.calendar)
    log({ round: i + 1, tick: frame.tick, receipts, sales, charges, checkpoint_bytes: Buffer.byteLength(saved) })
  }
  assert.ok(elapsed() >= minutes * 60_000)
  assert.deepEqual(errors, [])
  log({ verified_minutes: minutes, seconds: elapsed() / 1000, tick: frame.tick, sessions: sessions.size })
})
