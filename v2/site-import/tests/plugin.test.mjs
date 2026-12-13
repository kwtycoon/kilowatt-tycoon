import assert from 'node:assert/strict'
import { test } from 'node:test'
import { mountSite } from '../client.mjs'
import { opening } from '../../../assets/js/site/opening.js'
import { sites, observe } from '../demo/network.mjs'

test('a saved layout keeps a quiet depot on the same map when the fleet leaves', () => {
  const { snapshot } = observe(sites.find(s => s.id === 'depot'), 0)
  const { location, sessions, vehicles } = snapshot
  const busy = opening({ location, sessions, vehicles, layout: 'fleet-depot', traffic: 'off' })
  assert.equal(busy.rows.length, 20)
  assert.equal(busy.rows[0].vehicle_type, 'bus')
  const vacant = { ...location, evses: location.evses.map(e => ({ ...e, status: 'AVAILABLE' })) }
  assert.equal(opening(vacant).layout, 'quick-charge')
  const quiet = opening({ location: vacant, layout: 'fleet-depot', traffic: 'off' })
  assert.equal(quiet.layout, busy.layout)
  assert.deepEqual(quiet.rows.map(r => r.uid), busy.rows.map(r => r.uid))
  assert.ok(quiet.rows.every(r => !r.vehicle_type))
  assert.equal(quiet.traffic, 'off')
})

test('automatic layouts honor parking, specialty fleets and public hub precedence', () => {
  const { snapshot: { location, sessions } } = observe(sites.find(s => s.id === 'express'), 0)
  const select = (type, fields) => opening({
    location: { ...location, ...fields }, sessions,
    vehicles: { [sessions[0].id]: type },
  }).layout
  assert.equal(select('bus', { parking_type: 'ON_STREET' }), 'curbside')
  assert.equal(select('speedboat'), 'marina')
  assert.equal(select('snowmobile'), 'frostpeak')
  assert.equal(select('wheel_loader'), 'dirtworks')
  assert.equal(select('motorcycle'), 'scooter-alley')
  assert.equal(select('semi', { publish: true }), 'quick-charge')
  assert.equal(select('semi', { publish: false }), 'fleet-depot')
  assert.equal(select('bus'), 'fleet-depot')
  assert.equal(select('tractor'), 'fleet-depot')
  assert.equal(select('sedan'), 'quick-charge')
})

test('only the intended frame can request data and stale reads never win', async t => {
  const origin = 'https://game.example'
  const host = new EventTarget()
  host.location = new URL('https://portal.example/locations')
  const previous = globalThis.window
  globalThis.window = host
  t.after(() => {
    if (previous === undefined) delete globalThis.window
    else globalThis.window = previous
  })
  const sent = [], reads = []
  const frame = {
    contentWindow: { postMessage: (...args) => sent.push(args) },
    remove() { this.removed = true },
  }
  const game = mountSite(frame, origin + '/play/', () => new Promise(resolve => reads.push(resolve)))
  assert.equal(frame.src, 'https://game.example/play/#embed=https%3A%2F%2Fportal.example')
  const ready = fields => host.dispatchEvent(Object.assign(new Event('message'), {
    origin, source: frame.contentWindow,
    data: { type: 'kwt:ready', request_id: 'load-' + reads.length, contract_version: 1 }, ...fields,
  }))
  ready({ origin: 'https://another.example' })
  ready({ source: {} })
  ready({ data: { type: 'other' } })
  assert.equal(reads.length, 0)
  ready()
  ready()
  reads[1]({ id: 'current' })
  reads[0]({ id: 'stale' })
  await Promise.resolve()
  assert.deepEqual(sent, [[{ type: 'kwt:open', contract_version: 1, request_id: 'load-1',
    site: { id: 'current' } }, origin]])
  ready()
  game.close()
  reads[2]({ id: 'closed' })
  ready()
  await Promise.resolve()
  assert.equal(sent.length, 1)
  assert.equal(reads.length, 3)
  assert.ok(frame.removed)
})
