// The installed host against a CSMS and a VTN on real local sockets. The test
// moves the clock, and lets every message arrive before the next step.
import assert from 'node:assert/strict'
import { once } from 'node:events'
import { mkdtempSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { setTimeout as delay } from 'node:timers/promises'
import { CommandStatus, OcppVersion, openNetwork, peerUrl, serveOcpi, setBreaker } from '@kwt/host/node'

const { WebSocketServer } = createRequire(process.env.KWT_BUILD_TOOLS)('ws')
const accepted = { status: 'Accepted' }

async function listen(t, server) {
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  t.after(() => { server.closeAllConnections(); server.close() })
  return '127.0.0.1:' + server.address().port
}

class Csms {
  sockets = new Map()
  calls = []
  transactions = 0
  now = 0
  errors = []

  async start(t) {
    const http = createServer()
    const server = new WebSocketServer({ server: http, handleProtocols: ([first]) => first })
    server.on('connection', (socket, { url, headers }) => {
      assert.equal(headers.authorization, 'Bearer central')
      const name = url.slice('/ocpp/'.length)
      this.sockets.set(name, socket)
      socket.on('close', () => { if (this.sockets.get(name) === socket) this.sockets.delete(name) })
      socket.on('message', data => {
        const [kind, id, action, body] = JSON.parse(data)
        if (kind === 4) this.errors.push([id, action])
        if (kind !== 2) return
        this.calls.push({ name, id, action, body })
        socket.send(JSON.stringify([3, id, this.reply(action)]))
      })
    })
    return { url: 'ws://' + await listen(t, http) + '/ocpp', token: 'central' }
  }

  reply(action) {
    const currentTime = new Date(this.now).toISOString()
    if (action === 'BootNotification') return { ...accepted, interval: 30, currentTime }
    if (action === 'Heartbeat') return { currentTime }
    if (action === 'Authorize') return { idTokenInfo: accepted, idTagInfo: accepted }
    if (action === 'StartTransaction') return { transactionId: ++this.transactions, idTagInfo: accepted }
    return {}
  }

  sent(...actions) {
    return this.calls.filter(c => actions.includes(c.action) || actions.includes(c.body.eventType))
  }
}

class Vtn {
  events = []
  objects = { vens: [], resources: [], reports: [] }
  failures = []

  async start(t) {
    const server = createServer(async (req, res) => {
      assert.equal(req.headers.authorization, 'Bearer utility')
      const url = new URL(req.url, 'http://localhost')
      const list = this.objects[url.pathname.slice(1)]
      const reply = (status, body) => res.writeHead(status, { 'Content-Type': 'application/json' }).end(JSON.stringify(body))
      if (url.pathname === '/events') {
        assert.equal(url.searchParams.get('programID'), 'program-1')
        return reply(200, this.events)
      }
      if (req.method === 'GET') return reply(200, list)
      let text = ''
      for await (const chunk of req) text += chunk
      const body = JSON.parse(text)
      const failure = this.failures.findIndex(([path]) => '/' + path === url.pathname)
      if (failure >= 0) return reply(this.failures.splice(failure, 1)[0][1], {})
      const same = list.some(o => body.venName ? o.venName === body.venName : body.resourceName && o.resourceName === body.resourceName)
      if (same) return reply(409, {})
      list.push({ ...body, id: 'object-' + list.length })
      reply(201, list.at(-1))
    })
    return { url: 'http://' + await listen(t, server), token: 'utility' }
  }

  limit(kw, start, seconds) {
    const type = 'IMPORT_CAPACITY_LIMIT'
    this.events = [{
      id: 'event-1', programID: 'program-1', targets: ['express-1'],
      payloadDescriptors: [{ objectType: 'EVENT_PAYLOAD_DESCRIPTOR', payloadType: type, units: 'KW' }],
      intervalPeriod: { start: new Date(start).toISOString(), duration: 'PT' + seconds + 'S' },
      intervals: [{ id: 0, payloads: [{ type, values: [kw] }] }],
    }]
  }
}

// Two cars, ten minutes each.
const sites = [{ site: 2, layout: 'Express', seed: 1, arrivals_until: 0, random_faults: false }, {
  site: 1, layout: 'Express', seed: 3, arrivals_until: 40, random_faults: false,
  traffic_profile: { custom: {
    arrivals_per_day: 86400, hourly_weights: Array(24).fill(1), dc_kwh: [20, 20], dc_minutes: [10, 10],
  } },
}]

for (const version of Object.values(OcppVersion)) {
  test(version + ' network with a CSMS, an OCPI partner and a utility', async t => {
    const directory = mkdtempSync(join(tmpdir(), 'kwt-online-'))
    t.after(() => rmSync(directory, { recursive: true }))
    const file = join(directory, 'network.json')
    const central = new Csms()
    const utility = new Vtn()
    utility.failures.push(['resources', 500], ['reports', 404])
    let now = central.now = Date.parse('2027-06-01T12:00:00Z')
    const options = {
      sites, code: 'E01', version, program: 'program-1', now,
      csms: await central.start(t), vtn: await utility.start(t),
    }
    let online = openNetwork(options, file)
    t.after(async () => { await online.close(); online.group.free() })
    // Each round trip takes a few turns of the event loop.
    const until = async (done, what, seconds = 1500) => {
      for (let i = 0; i < seconds * 2 && !done(); i++) {
        online.wake(now += 500)
        central.now = now
        await delay(1)
      }
      assert.ok(done(), what + ' ' + JSON.stringify({ calls: central.calls.slice(-6), outlets: site().outlets }))
    }
    const site = () => JSON.parse(online.company.advance(0)).sites.find(s => s.id === 1)
    await until(() => central.sent('BootNotification').length === 4, 'every charger registers')
    const names = online.group.stations.map(s => online.name(s))
    assert.deepEqual([...central.sockets.keys()].sort(), names.sort())
    await until(() => utility.objects.resources.length === 2, 'the VEN registers its sites, also after an error')

    const begins = () => central.sent('StartTransaction', 'Started')
    const ends = () => central.sent('StopTransaction', 'Ended')
    await until(() => begins().length === 2, 'two cars charge')
    await until(() => site().grid.current_kw > 60, 'full power')
    utility.limit(50, now, 60)
    await until(() => site().import_limit_kw === 50, 'the utility limits the site', 30)
    await until(() => utility.objects.reports.length > 0, 'the site reports its demand', 90)
    const demand = utility.objects.reports[0].resources[0].intervals[0].payloads.find(p => p.type === 'DEMAND')
    assert.ok(demand.values[0] <= 50.01, JSON.stringify(demand))
    await until(() => site().import_limit_kw === null, 'the limit ends', 90)

    // There is no device behind a charger to ask for its logs.
    central.sockets.get(names[0]).send(JSON.stringify([2, 'vendor', 'DataTransfer', { vendorId: 'example' }]))
    await delay(20)
    online.save(file)
    await until(() => central.errors.some(([id, code]) => id === 'vendor' && code === 'NotSupported'), 'the request is declined')
    assert.throws(() => openNetwork({ ...options, vtn: undefined }, file), /another --state/)

    // The same network continues from its file, and repeats nothing.
    online.save(file)
    await online.close()
    online.group.free()
    online = openNetwork(options, file)
    await until(() => central.sockets.size === 4, 'every charger connects again', 30)
    assert.equal(begins().length, 2)
    assert.equal(utility.objects.vens.length, 1)

    // A charger without power hangs up. Its sale arrives when it is back.
    const station = online.group.stations.find(s => online.name(s) === 'E01-1-1')
    const name = online.name(station)
    const charger = { location: 1, serial: 1 }
    const breaker = open => setBreaker(online.company, charger, open)
    assert.equal(breaker(true).status, CommandStatus.Applied)
    await until(() => !central.sockets.has(name), 'the dark charger hangs up', 30)
    await until(() => ends().some(c => c.name !== name), 'the other car leaves')
    assert.ok(!ends().some(c => c.name === name))

    const ocpi = await serveOcpi(online, { token: 'partner' })
    t.after(() => ocpi.close())
    const get = (path, token = 'partner', init) => fetch('http://127.0.0.1:' + ocpi.address().port + '/ocpi/' + path,
      { ...init, headers: { Authorization: 'Token ' + Buffer.from(token).toString('base64') } })
    assert.equal((await get('versions', 'wrong')).status, 401)
    assert.equal((await get('2.3.0/locations', 'partner', { method: 'POST' })).status, 405)
    const read = async module => (await (await get('2.3.0/' + module)).json()).data
    const { evses } = (await read('locations')).find(l => l.evses.some(e => e.uid === name))
    assert.equal(evses.find(e => e.uid === name).status, 'INOPERATIVE')
    breaker(false)
    await until(() => ends().length === 2, 'the stored sale arrives')
    const cdrs = await read('cdrs')
    assert.equal(cdrs.length, 2)
    const { name: seller, body: end } = ends().find(c => c.name !== name)
    const cdr = cdrs.find(c => c.cdr_location.evse_uid === seller)
    const register = end.meterStop ?? end.meterValue.at(-1).sampledValue
      .find(v => (v.measurand ?? 'Energy.Active.Import.Register') === 'Energy.Active.Import.Register').value
    const begin = begins().find(c => c.name === seller).body
    const before = begin.meterStart ?? begin.meterValue.at(-1).sampledValue
      .find(v => (v.measurand ?? 'Energy.Active.Import.Register') === 'Energy.Active.Import.Register').value
    assert.ok(Math.abs(cdr.total_energy * 1000 - (register - before)) <= 1, cdr.total_energy + ' ' + register)
  })
}

test('credentials only leave this machine encrypted', () => {
  assert.equal(peerUrl('wss://central.example/ocpp/', 'ws'), 'wss://central.example/ocpp')
  assert.equal(peerUrl('http://127.0.0.1:80/vtn', 'http'), 'http://127.0.0.1/vtn')
  assert.throws(() => peerUrl('ws://central.example', 'ws'), /wss/)
  assert.throws(() => peerUrl('https://user:key@vtn.example', 'http'), /credentials/)
})
