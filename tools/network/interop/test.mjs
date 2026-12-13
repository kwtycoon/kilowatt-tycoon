import assert from 'node:assert/strict'
import { once } from 'node:events'
import { writeFile } from 'node:fs/promises'
import { test } from 'node:test'
import { pathToFileURL } from 'node:url'
import {
  createCompany, handleOcpi, Host, Layout, OcppVersion, ProtocolGroup, ProtocolRoutes,
  serve, TICK_HZ, TrafficProfile,
} from '@kwt/host/node'
import { EV9_AC_KW, INITIAL_KW, IONIQ_6_AC_KW, LIMITED_KW } from './evidence.mjs'
import { Peer } from './peer.mjs'
import { Link } from './link.mjs'
import { inventory, power, reconcile } from './reconcile.mjs'
import { Roaming } from './roaming.mjs'

const [python, checkout, executable, game, browser] = process.argv.slice(2)
const runs = []
const csms = new Peer(python, '-u', 'csms.py', checkout)
const server = await csms.read()
csms.port = server.port
const network = 'interop', code = 'E01'
const epoch = '2027-04-01T12:00:00Z'

function create(version, roaming) {
  const routes = new ProtocolRoutes([{ network, code, csms: 'everest', emsp: 'kit', callbacks: roaming.callbacks }])
  const sites = [Layout.Edison, Layout.FirstStreet].map((layout, i) => ({
    site: i + 1, layout, supervised: true, seed: 42, traffic_profile: TrafficProfile.Accelerated,
    arrivals_until: i === 0 ? 9001 : 31, admission_timeout_ticks: 900,
  }))
  const company = createCompany({ networkId: network, epoch, sites })
  const group = ProtocolGroup.attach(company, {
    ocpp: version,
    ocpi: { network_code: code, base_url: roaming.url, country_code: 'NL', party_id: 'TNM' },
  })
  return { group, routes, links: group.stations.map(station => new Link(group, station, routes, csms)) }
}

async function run(t, version) {
  const roaming = new Roaming(executable)
  await roaming.start()
  const { group, routes, links } = create(version, roaming)
  const { company } = group
  const host = new Host(company)
  let http
  let gameTabs
  const [dc, , , , idle] = links
  const frame = () => JSON.parse(company.advance(0))
  const events = []
  let cursor = 0
  const step = async seconds => {
    for (let i = 0; i < seconds; i++) {
      company.step(TICK_HZ)
      await Promise.all(links.map(link => link.follow()))
      await roaming.flush()
      const batch = JSON.parse(company.events_since(BigInt(cursor)))
      cursor = batch.through
      assert.ok(!batch.gap)
      events.push(...batch.events)
    }
  }
  try {
    await roaming.register(group, routes)
    assert.equal(links.length, 5)
    assert.deepEqual(inventory(await roaming.call('locations')), Array(5).fill('AVAILABLE'))
    assert.deepEqual(roaming.pages, [['2.3.0/locations', 0], ['2.3.0/locations', 1]])
    const tariffs = await roaming.call('tariffs')
    assert.equal(tariffs.length, 2)
    assert.equal((await roaming.call('token')).type, 'RFID')
    for (const wire of links) await wire.open()

    await step(35)
    const start = frame()
    const street = start.sites[1]
    assert.deepEqual(street.outlets.slice(0, 2).map(o => street.visits[o.contact.visit].model),
      ['Kia EV9', 'Hyundai Ioniq 6'])
    power(start, INITIAL_KW)
    await step(60)
    const initial = power(frame(), INITIAL_KW)
    if (browser) {
      const { watch } = await import(pathToFileURL(browser))
      http = await serve(game, { host })
      const origin = 'http://127.0.0.1:' + http.address().port
      gameTabs = await watch(t, origin, frame())
      await gameTabs.inspect(frame())
      assert.equal(frame().tick, 95 * TICK_HZ)
    }
    const sessions = await roaming.call('sessions')
    assert.equal(sessions.length, 4)
    assert.ok(sessions.every(s => s.status === 'ACTIVE' && s.kwh > 0))
    assert.equal((await roaming.call('stored')).sessions.length, 4)

    // A player sets a higher ceiling on the same cabinet. The live CSMS
    // still controls the effective rate. Neither client sees the other's credentials.
    await gameTabs?.limit(60)
    await dc.limit(20)
    await idle.available(false)
    await step(7)
    await dc.close()
    await step(1)
    await dc.open()
    const limited = power(frame(), LIMITED_KW, true)
    await gameTabs?.inspect(frame())
    const statuses = inventory(await roaming.call('locations'))
    assert.deepEqual(statuses, ['CHARGING', 'CHARGING', 'CHARGING', 'CHARGING', 'INOPERATIVE'])
    if (gameTabs) {
      assert.equal(frame().sites[0].outlets[0].constraints.operator.kw, 60)
      await gameTabs.limit(null)
    }
    await idle.available(true)
    await dc.limit(null)
    await step(4)
    power(frame(), INITIAL_KW)
    assert.equal(frame().sites[0].outlets[0].constraints?.operator, undefined)
    await gameTabs?.inspect(frame())
    await dc.stop()
    await step(1)
    power(frame(), [0, 138, EV9_AC_KW, IONIQ_6_AC_KW])
    await gameTabs?.inspect(frame())
    // EVerest accepts online. Test denial using an actual CSMS-issued
    // local authorization list, installed before the next arrival.
    await dc.block('visit-00002')

    for (const op of ['set', 'read', 'clear', 'stop']) {
      const uid = op === 'stop' ? 'E01-2-2' : 'E01-2-1'
      const session = sessions.find(s => s.evse_uid === uid)
      const reply = await roaming.call(op, session.id)
      assert.equal(reply.result, 'ACCEPTED')
      assert.ok(!(await roaming.call('stored')).results.some(r => r.id === op))
      await step(3)
      const ev9 = ['set', 'read'].includes(op) ? 3.5 : EV9_AC_KW
      power(frame(), [0, 138, ev9, op === 'stop' ? 0 : IONIQ_6_AC_KW])
      await gameTabs?.inspect(frame())
    }
    await step(208)
    await gameTabs?.inspect(frame())
    const checks = await reconcile({ group, links, roaming, events, epoch, frame: frame() })
    const errors = []
    for (const link of links) {
      for (const frame of link.frames.filter(f => f.error)) {
        t.diagnostic([link.name, frame.action, frame.error].join(' '))
        errors.push({ station: link.name, action: frame.action, code: frame.error })
      }
    }

    // Replay the host's stop after restoring the whole protocol group.
    // The original OCPI response should survive with no new command or income.
    const snapshot = group.checkpoint(host.playerState())
    const { group: replay, privateState } = ProtocolGroup.restore(snapshot)
    try {
      const restored = new Host(replay.company, privateState)
      assert.equal(restored.playerState(), privateState)
      const before = replay.company.business_report()
      const response = handleOcpi(replay.cpo, roaming.stop.message)
      assert.deepEqual(response, roaming.stop.response)
      assert.deepEqual(replay.take(replay.cpo), [])
      assert.equal(replay.company.business_report(), before)
      assert.equal(before, company.business_report())
    } finally {
      replay.free()
    }
    const result = { version, csms: server.revision, library: server.ocpp,
      initial, limited, call_errors: errors, ...checks }
    t.diagnostic(JSON.stringify(result))
    runs.push(result)
  } finally {
    if (http) {
      const closed = once(http, 'close')
      http.close()
      await closed
    }
    await Promise.all(links.map(l => l.close()))
    group.free()
    await roaming.close()
  }
}

try {
  for (const version of [OcppVersion.V16, OcppVersion.V201]) {
    await test('independent peers ' + version + ' and OCPI 2.3.0', t => run(t, version))
  }
} finally {
  await csms.close()
}

// The runner publishes this file only after a zero exit and a second check
// of both release digests. The working directory is an isolated temporary app.
await writeFile('runs.json', JSON.stringify(runs))
