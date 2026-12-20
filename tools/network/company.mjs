// Full-game host acceptance. This process supplies no connection, timers,
// filesystem or rendering globals to the guest.
import assert from 'node:assert/strict'
import { loadGuest } from './guest.mjs'

const { bytes, freshGuest } = loadGuest(process.argv[2] ?? 'target/wasm-company', 'wasm_company', 'GameCompany')
const configs = ['Express', 'Edison', 'FirstStreet', 'EightBay'].map((layout, i) => ({
  layout, site: i + 1, start: 43200, seed: 42, supervised: false,
  traffic_profile: 'accelerated', random_faults: false, arrivals_until: i === 0 ? 30 : 0
}))
const Game = freshGuest()
let company = Game.with_id('company-test', JSON.stringify(configs))
let latest
function advance(ticks) {
  let frame
  do {
    const n = Math.min(30, ticks)
    frame = JSON.parse(company.advance(n))
    ticks -= n
  } while (ticks > 0)
  latest = frame
  return frame
}
function command(site, action, installation = 0) {
  const i = action.input?.outlet ?? action.order?.outlet ?? action.outlet
  const charger_id = latest.sites.find(s => s.id === site).outlets[i]?.charger_id
  return { network_id: latest.network_id, site, action, installation, charger_id }
}
function apply(...args) {
  company.apply(JSON.stringify(command(...args)))
}
function events(after) {
  return JSON.parse(company.events_since(BigInt(after)))
}
function restore() {
  const before = advance(0)
  const cursor = Math.max(0, before.event_cursor - 32)
  const history = events(cursor)
  const data = company.checkpoint()
  company.free()
  company = freshGuest().restore(data)
  const after = advance(0)
  assert.equal(after.network_id, 'company-test')
  assert.deepEqual(events(cursor), history)
  assert.equal(after.event_cursor, before.event_cursor)
  assert.equal(after.tick, before.tick)
  assert.equal(after.cash_cents, before.cash_cents)
  assert.deepEqual(after.sites, before.sites)
  return after
}
const state = advance(720)
assert.equal(state.sites.length, 4)
assert.ok(state.sites[0].outlets[0].kw > 60)
const kit = { finish: 2, swivel: true }
const tile = [2,1]
apply(2,{kind:'build',tool:'Sell',tile,kit})
assert.throws(() => apply(2,{kind:'build',tool:'Sell',tile,kit}), /equipment changed/)
apply(2,{kind:'build',tool:'ChargerDCFC50',tile,kit},1)
const rebuilt = restore()
assert.equal(rebuilt.tick, state.tick)
assert.equal(rebuilt.sites[1].outlets[1].finish, kit.finish)
assert.equal(rebuilt.sites[1].property.cabinets[1].connectors.finish, kit.finish)
assert.notDeepEqual(rebuilt.sites[1].outlets[1].charger_id, state.sites[1].outlets[0].charger_id)
apply(1,{kind:'upgrade',id:'DynamicPricing'})
apply(1,{kind:'strategy',control:'EnergyPrice',decrease:false})
const cap = command(1,{kind:'operate',input:{kind:'limit',outlet:0,kw:60}})
const wrong = {...cap, charger_id:state.sites[1].outlets[0].charger_id}
assert.equal(JSON.parse(company.execute(JSON.stringify(wrong))).status, 'rejected')
const result = JSON.parse(company.execute(JSON.stringify(cap)))
assert.equal(result.status, 'applied')
const batch = events(state.event_cursor)
assert.equal(batch.through, result.event_cursor)
assert.deepEqual(batch.events.map(e => Object.keys(e.event)[0]),
  ['charger_removed', 'charger_installed', 'tariff_changed', 'limit_changed'])
assert.deepEqual(batch.events.at(-1).event.limit_changed.charger, cap.charger_id)
apply(3,{kind:'hero',order:{order:'guard',outlet:0}})
apply(4,{kind:'hero',order:{order:'guard',outlet:1}})
const step = advance(30)
assert.ok(step.cash_cents < state.cash_cents)
assert.equal(step.sites[0].outlets[0].kw,60)
assert.ok(step.sites[0].price > state.sites[0].price)
assert.equal(step.sites[1].outlets[1].rating,50)
assert.equal(step.sites[1].installation,2)
assert.ok(step.sites[1].lot)
for (const i of [2,3]) assert.notDeepEqual(step.sites[i].property.hero.position,state.sites[i].property.hero.position)
const saved = restore()
// The host and the HUD act on one restored world. Never allow the client
// decoder to forward a trusted operation or scenario command.
function operate(operation) {
  const body = JSON.stringify({ type:'operate', network_id:saved.network_id, operation })
  assert.throws(() => company.execute(body))
  const reply = JSON.parse(company.operate(body))
  assert.equal(reply.status, 'applied')
  assert.equal(reply.tick, saved.tick)
}
assert.throws(() => company.operate(JSON.stringify({type:'drain'})))
operate({ kind:'limit', charger:cap.charger_id, kw:55.5 })
const tariff = structuredClone(saved.sites[0].tariff)
tariff.flat.price_kwh = 0.65
operate({ kind:'set_tariff', location:1, tariff })
const next = advance(60)
assert.equal(next.sites[0].outlets[0].kw,55.5)
assert.equal(next.sites[0].price,0.65)
assert.equal(next.sites[0].property.strategy.pricing.flat.price_kwh,0.65)
const updates = events(saved.event_cursor)
assert.equal(updates.through, next.event_cursor)
assert.equal(updates.events.filter(e => e.event.tariff_changed).length,1)
assert.equal(updates.events.filter(e => e.event.charging_started).length,0)
assert.equal(updates.events.filter(e => e.event.meter_updated?.power_kw === 55.5).length,60)
assert.ok(next.sites[0].outlets[0].wh > saved.sites[0].outlets[0].wh)
assert.deepEqual(next.sites[0].outlets[0].contact,saved.sites[0].outlets[0].contact)
assert.deepEqual(next.sites[0].outlets[0].contact,state.sites[0].outlets[0].contact)
const complete = advance(1500)
for (const i of [2,3]) assert.equal(complete.sites[i].property.hero.assignment.activity,'Guarding')
assert.equal(complete.company.game.sessions_completed,1)
assert.equal(complete.sites[0].outlets[0].receipts,1)
assert.equal(restore().company.game.sessions_completed,1)
company.free()
console.log('Company Wasm passed', { bytes:bytes.length, tick:complete.tick, controllers:1, sites:complete.sites.length })

// Run through midnight on four busy lots. Restoring while several different
// loads share a transformer must preserve even the last bit of the grid meter.
function compareRestores() {
  const network_id = 'mixed-traffic'
  const sites = JSON.stringify(configs.map((config, i) => ({
    ...config, start: 86356, utc_start: 86356, seed: 1500 + i,
    supervised: true, random_faults: true, arrivals_until: 3500
  })))
  const live = freshGuest().with_id(network_id, sites)
  let resumed = freshGuest().with_id(network_id, sites)
  let cursor = 0, restores = 0, frame
  const started = new Set(), stopped = new Set()
  function restart() {
    const data = resumed.checkpoint()
    resumed.free()
    resumed = freshGuest().restore(data)
    assert.deepEqual(JSON.parse(resumed.advance(0)), JSON.parse(live.advance(0)))
    restores++
  }
  function send(operation, status) {
    const json = JSON.stringify({ type: 'operate', network_id, operation })
    const reply = JSON.parse(live.operate(json))
    assert.equal(reply.status, status, reply.reason)
    assert.deepEqual(JSON.parse(resumed.operate(json)), reply)
  }
  // Exercise the same load changes, then allow up to one simulated minute
  // for the final visits to settle. Compare every event during both phases.
  const mixedSteps = 320
  for (let i = 1; i <= mixedSteps + 60; i++) {
    // Vary delivery cadence independently of the 30 Hz simulation.
    const ticks = i <= mixedSteps && i % 7 === 0 ? 17 : 30
    frame = JSON.parse(live.advance(ticks))
    assert.deepEqual(JSON.parse(resumed.advance(ticks)), frame, 'company tick ' + frame.tick)
    const batch = JSON.parse(live.events_since(BigInt(cursor)))
    assert.deepEqual(JSON.parse(resumed.events_since(BigInt(cursor))), batch)
    for (const { event, sequence } of batch.events) {
      assert.equal(sequence, ++cursor)
      if (event.charging_started) {
        const id = JSON.stringify(event.charging_started.session)
        assert.ok(!started.has(id))
        started.add(id)
      }
      if (event.charging_stopped) {
        const id = JSON.stringify(event.charging_stopped.reading.session)
        assert.ok(started.has(id) && !stopped.has(id))
        stopped.add(id)
      }
    }
    assert.equal(cursor, frame.event_cursor)
    for (const site of frame.sites) {
      for (const outlet of site.outlets) {
        if (outlet.awaiting_admission) {
          const { visit, attempt } = outlet.contact
          send({ kind: 'authorize', visit, attempt, allow: true }, 'pending')
          // Restore between a grant and its first physical effect.
          if (restores < 10) restart()
        }
        if (i <= mixedSteps && outlet.charging && i % 11 === 0) {
          const kw = i % 22 === 0 ? 0 : 23.5
          send({ kind: 'limit', charger: outlet.charger_id, kw, until: frame.tick + 31 }, 'applied')
        }
      }
    }
    if (i % 25 === 0) restart()
    if (i >= mixedSteps && stopped.size === started.size) break
  }
  restart()
  assert.equal(frame.company.day, 2)
  assert.ok(started.size > configs.length)
  assert.deepEqual(stopped, started)
  assert.equal(frame.company.game.sessions_completed, stopped.size)
  assert.throws(() => resumed.events_since(0n), /event cursor/)
  live.free()
  resumed.free()
  console.log('Mixed traffic Wasm passed', { tick: frame.tick, restores, events: cursor, sessions: stopped.size })
}
compareRestores()
