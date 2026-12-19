import assert from 'node:assert/strict'
import { GameCompany, OcppStation, OcpiCpo } from './examples/runtime.mjs'
import { ProtocolGroup } from './examples/protocol-group.mjs'
import { ProtocolRoutes } from './examples/protocol-routes.mjs'
import { Peer } from './peer.mjs'
import { Link } from './link.mjs'
import { inventory, power, reconcile } from './reconcile.mjs'
import { Roaming } from './roaming.mjs'

const [python, checkout, executable] = process.argv.slice(2)
const csms = new Peer(python, '-u', 'csms.py', checkout)
const server = await csms.read()
csms.port = server.port
const network = 'interop', code = 'E01'
const epoch = '2027-04-01T12:00:00Z'

function create(version, roaming) {
  const routes = new ProtocolRoutes([{ network, code, csms: 'everest', emsp: 'kit', callbacks: roaming.callbacks }])
  const sites = ['Edison', 'FirstStreet'].map((layout, i) => ({
    site: i + 1, layout, supervised: true, seed: 42, traffic_profile: 'accelerated',
    arrivals_until: i === 0 ? 9001 : 31, admission_timeout_ticks: 900,
  }))
  const company = GameCompany.with_epoch(network, epoch, JSON.stringify(sites))
  const equipment = JSON.parse(company.equipment())
  const stations = equipment.map(({ id }) => new OcppStation(company, JSON.stringify(id), version))
  const cpo = new OcpiCpo(company, JSON.stringify({ network_code: code, base_url: roaming.url, country_code: 'NL', party_id: 'TNM' }))
  const group = new ProtocolGroup(company, stations, cpo)
  return { group, routes, links: stations.map(station => new Link(group, station, routes, csms)) }
}

async function run(version) {
  const roaming = new Roaming(executable)
  await roaming.start()
  const { group, routes, links } = create(version, roaming)
  const { company, cpo } = group
  const [dc, , , , idle] = links
  const frame = () => JSON.parse(company.advance(0))
  const events = []
  let cursor = 0
  const step = async seconds => {
    for (let i = 0; i < seconds; i++) {
      company.step(30)
      await Promise.all(links.map(link => link.socket.readyState === WebSocket.OPEN && link.settle()))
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
    const baseline = [138, 19.32, 11.5, 11.5]
    power(frame(), baseline)
    await step(60)
    const initial = power(frame(), baseline)
    const sessions = await roaming.call('sessions')
    assert.equal(sessions.length, 4)
    assert.ok(sessions.every(s => s.status === 'ACTIVE' && s.kwh > 0))
    assert.equal((await roaming.call('stored')).sessions.length, 4)

    await dc.limit(20)
    await idle.available(false)
    await step(7)
    await dc.close()
    await step(1)
    await dc.open()
    const limited = power(frame(), [20, 137.32, 11.5, 11.5], true)
    const statuses = inventory(await roaming.call('locations'))
    assert.deepEqual(statuses, ['CHARGING', 'CHARGING', 'CHARGING', 'CHARGING', 'INOPERATIVE'])
    await idle.available(true)
    await dc.limit(null)
    await step(4)
    power(frame(), baseline)
    await dc.stop()
    await step(1)
    power(frame(), [0, 138, 11.5, 11.5])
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
      power(frame(), [0, 138, ['set', 'read'].includes(op) ? 3.5 : 11.5, op === 'stop' ? 0 : 11.5])
    }
    await step(208)
    const rows = await reconcile({ group, links, roaming, events, epoch, frame: frame() })

    // Replay the host's stop after restoring the whole protocol group.
    // The original OCPI response should survive with no new command or income.
    const snapshot = group.checkpoint()
    const replay = ProtocolGroup.restore(snapshot).group
    try {
      const before = replay.company.business_report()
      const response = JSON.parse(replay.cpo.handle_request(JSON.stringify(roaming.stop.message)))
      assert.deepEqual(response, roaming.stop.response)
      assert.deepEqual(replay.take(replay.cpo), [])
      assert.equal(replay.company.business_report(), before)
      assert.equal(before, company.business_report())
    } finally {
      replay.free()
    }
    console.log(JSON.stringify({ version, csms: server.revision, library: server.ocpp,
      initial, limited, callbacks: 4, denied: 1, rows }))
  } finally {
    await Promise.all(links.map(l => l.close()))
    group.free()
    await roaming.close()
  }
}

try {
  for (const version of ['ocpp1.6', 'ocpp2.0.1']) await run(version)
} finally {
  await csms.close()
}
