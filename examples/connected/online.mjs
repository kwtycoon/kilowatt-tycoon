// One live network on your own CSMS, OCPI partner and OpenADR VTN, with the
// game as its console. Everything listens on loopback. Add your own sign-in
// and TLS before anyone else can reach it.
import { randomUUID, timingSafeEqual } from 'node:crypto'
import { once } from 'node:events'
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { isDeepStrictEqual, parseArgs } from 'node:util'
import {
  createCompany, createStation, handleOcpi, Layout, OcpiMethod, OcppVersion, readEquipment, TICK_HZ,
} from './runtime.mjs'
import { ProtocolGroup } from './protocol-group.mjs'
import { serve } from './serve.mjs'
import { Host } from './wasm-host.mjs'

const RECONNECT_MS = 5_000
const POLL_MS = 10_000
const SAVE_MS = 10_000
const PAGE = 50

// Credentials only travel encrypted, or stay on this machine.
export function peerUrl(text, scheme) {
  const url = new URL(text)
  const local = ['localhost', '127.0.0.1', '[::1]'].includes(url.hostname)
  if (url.protocol !== scheme + 's:' && !(local && url.protocol === scheme + ':')) {
    throw new Error('Use ' + scheme + 's:// for ' + url.host)
  }
  if (url.username || url.password || url.search || url.hash) throw new Error('Keep credentials out of the URL')
  return url.href.replace(/\/$/, '')
}

const bearer = token => token ? { Authorization: 'Bearer ' + token } : {}

export class Online extends Host {
  #sockets = new Map()
  #retryAt = new Map()
  #nextPoll = 0
  #now = 0
  #polling

  constructor(group, { code, version, csms, vtn, log = () => {} }, players) {
    super(group.company, players)
    Object.assign(this, { group, code, version, csms, vtn, log })
  }

  // Nothing but this call moves the clock. A late wake catches up in steps.
  wake(now) {
    this.#now = now
    this.company.expire_players(now)
    const due = Math.min(Number(this.company.ticks_due(now)), TICK_HZ)
    for (let i = 0; i < due; i++) {
      this.company.step(1)
      this.exchange()
    }
    if (this.group.ven && now >= this.#nextPoll) {
      this.#nextPoll = now + POLL_MS
      this.#polling ??= this.#utility().finally(() => { this.#polling = undefined })
    }
  }

  exchange() {
    this.group.sync()
    for (const adapter of this.group.endpoints) {
      for (const { id } of this.group.take(adapter)) {
        this.group.execute(adapter, id, true)
        this.group.complete(adapter, id)
      }
    }
    if (this.csms) this.#stations()
  }

  // Players buy and sell chargers. Every command above has its result, so the
  // group can be put together again.
  #stations() {
    const known = new Map(this.group.stations.map(s => [this.name(s), s]))
    const stations = this.group.stations.filter(s => !s.is_retired() || s.reachable())
    const added = readEquipment(this.company).filter(({ id }) => !known.has(this.#name(id)))
    if (added.length || stations.length < this.group.stations.length) {
      for (const station of known.values()) if (!stations.includes(station)) this.#drop(station)
      stations.push(...added.map(({ id }) => createStation(this.company, id, this.version)))
      this.group = new ProtocolGroup(this.company, stations, this.group.cpo, this.group.ven)
    }
    for (const station of stations) {
      const socket = this.#sockets.get(station)
      if (socket?.readyState === WebSocket.OPEN) this.#send(station, socket)
      if (socket && !station.reachable()) this.#hangUp(station)
      if (!socket && station.reachable() && this.#now >= (this.#retryAt.get(station) ?? 0)) this.#dial(station)
    }
  }

  #name({ location, serial }) {
    return [this.code, location, serial].join('-')
  }

  name(station) {
    return this.#name(JSON.parse(station.identity()).charger)
  }

  #dial(station) {
    const name = this.name(station)
    const { protocol } = JSON.parse(station.identity())
    const socket = new WebSocket(this.csms.url + '/' + name, {
      protocols: [protocol], headers: bearer(this.csms.token),
    })
    this.#sockets.set(station, socket)
    const current = () => this.#sockets.get(station) === socket
    socket.onopen = () => {
      if (!current()) return
      // Nobody knows whether the last call arrived. Ask under the same ID.
      const unanswered = station.in_flight()
      station.connected()
      this.#send(station, socket, unanswered)
    }
    socket.onmessage = ({ data }) => {
      if (!current()) return
      this.log('ocpp', name, 'in', data)
      try {
        station.receive(data)
      } catch (error) {
        console.error(name + ': ' + error)
      }
      this.#send(station, socket)
    }
    socket.onerror = () => {}
    socket.onclose = () => {
      if (!current()) return
      this.#sockets.delete(station)
      this.#retryAt.set(station, this.#now + RECONNECT_MS)
      station.disconnected()
    }
  }

  // This host has no device behind the chargers. The peer gets NotSupported.
  #send(station, socket, unanswered) {
    this.#decline(station)
    const frames = station.take_outbound()
    if (unanswered && !frames.includes(unanswered)) frames.unshift(unanswered)
    for (const frame of frames) {
      this.log('ocpp', this.name(station), 'out', frame)
      socket.send(frame)
    }
  }

  #decline(station) {
    for (const request of station.take_host_requests()) station.host_unavailable(JSON.parse(request)[1])
  }

  #hangUp(station) {
    const socket = this.#sockets.get(station)
    if (!socket) return
    this.#sockets.delete(station)
    station.disconnected()
    socket.close()
  }

  #drop(station) {
    this.#hangUp(station)
    this.#retryAt.delete(station)
    station.free()
  }

  // The last known limits stay in force while the VTN can't be reached.
  async #utility() {
    const { ven } = this.group
    try {
      const events = []
      for (let page; page === undefined || page.length === PAGE;) {
        const query = new URLSearchParams(JSON.parse(ven.events_query(events.length)))
        page = await this.#vtn('events?' + query)
        events.push(...page)
      }
      ven.receive_events(JSON.stringify(events))
      for (let outbound; (outbound = JSON.parse(ven.take_outbound())).length;) {
        let failed
        for (const { id, path, body } of outbound) {
          try {
            ven.receive_response(BigInt(id), JSON.stringify(await this.#vtn(path, body)))
          } catch (error) {
            // A report for an event that is gone can never succeed. Drop it.
            if (path === 'reports' && [400, 404, 409, 410, 422].includes(error.status)) {
              console.error('VTN: dropped a report, ' + error)
              ven.receive_response(BigInt(id), '{}')
            } else {
              ven.retry(BigInt(id))
              failed = error
            }
          }
        }
        if (failed) throw failed
      }
    } catch (error) {
      console.error('VTN: ' + error)
    }
  }

  async #vtn(path, body) {
    const response = await fetch(this.vtn.url + '/' + path, {
      method: body ? 'POST' : 'GET', redirect: 'error', signal: AbortSignal.timeout(10_000),
      headers: { ...bearer(this.vtn.token), 'Content-Type': 'application/json' },
      body: body && JSON.stringify(body),
    })
    this.log('openadr', path, body ? 'out' : 'in', JSON.stringify(body ?? null))
    // After a restart the VTN still has our VEN and resources.
    const [kind, name] = path === 'vens' ? ['venName', body?.venName] : ['resourceName', body?.resourceName]
    if (response.status === 409 && name) {
      const found = await this.#vtn(path + '?' + new URLSearchParams({ [kind]: name }))
      const existing = found.find(object => object[kind] === name)
      if (existing) return existing
    }
    if (!response.ok) throw Object.assign(new Error(path + ' returned ' + response.status), { status: response.status })
    return response.json()
  }

  save(file) {
    for (const station of this.group.stations) this.#decline(station)
    const record = this.group.checkpoint({ players: this.playerState(), setup: setup(this) })
    writeFileSync(file + '.tmp', record, { mode: 0o600 })
    renameSync(file + '.tmp', file)
  }

  async close() {
    for (const station of this.group.stations) this.#hangUp(station)
    await this.#polling
  }
}

// The partner's static token is agreed beforehand and only reads. For remote
// starts, reservations and pushed updates connect an eMSP to the group's CPO.
export async function serveOcpi(host, { token, port = 0 }) {
  const expected = Buffer.from('Token ' + Buffer.from(token).toString('base64'))
  const server = createServer(async (req, res) => {
    const reply = (status, body, headers) =>
      res.writeHead(status, { 'Content-Type': 'application/json', ...headers }).end(JSON.stringify(body))
    const given = Buffer.from(req.headers.authorization ?? '')
    if (given.length !== expected.length || !timingSafeEqual(given, expected)) return reply(401, {})
    if (req.method !== OcpiMethod.Get) return reply(405, {})
    try {
      const url = new URL(req.url, 'http://localhost')
      if (!url.pathname.startsWith('/ocpi/')) return reply(404, {})
      const query = Object.fromEntries(url.searchParams)
      for (const key of ['limit', 'offset', 'duration']) if (key in query) query[key] = Number(query[key])
      const request_id = req.headers['x-request-id'] ?? randomUUID()
      const path = url.pathname.slice('/ocpi/'.length)
      const request = { method: OcpiMethod.Get, request_id, path, query, body: null }
      const { status, body, headers } = handleOcpi(host.group.cpo, request)
      host.log('ocpi', path, 'read', JSON.stringify(body))
      reply(status, body, { 'X-Request-ID': request_id,
        'X-Correlation-ID': req.headers['x-correlation-id'] ?? randomUUID(), ...headers })
    } catch {
      reply(400, {})
    }
  })
  server.listen(port, '127.0.0.1')
  await once(server, 'listening')
  return server
}

// What a network keeps for life. Its chargers and drivers depend on it.
const setup = ({ code, version, csms, vtn }) =>
  ({ code, version: csms ? version : null, csms: !!csms, vtn: !!vtn })

// A resource is named after its layout. Sites that share one add their number.
function resources(sites) {
  const names = sites.map(({ layout }) => layout.toLowerCase())
  return Object.fromEntries(sites.map(({ site }, i) =>
    [site, names.filter(name => name === names[i]).length > 1 ? names[i] + '-' + site : names[i]]))
}

// Open a new network, or the saved one from the same release.
export function openNetwork(options, file) {
  const { sites, code, version = OcppVersion.V201, csms, vtn, program, ocpiUrl, now = Date.now() } = options
  let group, players
  if (file && existsSync(file)) {
    const saved = ProtocolGroup.restore(readFileSync(file, 'utf8'))
    group = saved.group
    players = saved.privateState.players
    if (!isDeepStrictEqual(saved.privateState.setup, setup({ ...options, version }))) {
      group.free()
      throw new Error('This network was saved with another code, OCPP version or set of servers: ' +
        JSON.stringify(saved.privateState.setup) + '. Use the same ones or another --state directory.')
    }
    for (const station of group.stations) station.disconnected()
  } else {
    const company = createCompany({
      networkId: code.toLowerCase(), nowMs: now,
      sites: sites.map(site => ({ supervised: !!csms, ...site })),
    })
    company.step(1)
    group = ProtocolGroup.attach(company, {
      ocpp: csms && version,
      ocpi: { network_code: code, push: false, ...(ocpiUrl && { base_url: ocpiUrl }) },
      openadr: vtn && {
        program_id: program, ven_name: code,
        resources: resources(sites),
      },
    })
  }
  const online = new Online(group, { ...options, version }, players)
  online.exchange()
  return online
}

async function main() {
  const { positionals: [directory = 'target/kwt-game-web'], values } = parseArgs({
    allowPositionals: true,
    options: {
      state: { type: 'string', default: 'target/kwt-online' }, sites: { type: 'string' },
      port: { type: 'string', default: '8765' }, 'ocpi-port': { type: 'string', default: '8766' },
      // The HTTPS address of your proxy, for links between pages.
      'ocpi-url': { type: 'string' },
      protocol: { type: 'string', default: OcppVersion.V201 }, code: { type: 'string', default: 'SIM' },
      log: { type: 'boolean', default: false },
    },
  })
  const { KWT_CSMS_URL, KWT_CSMS_BEARER, KWT_OCPI_TOKEN, KWT_VTN_URL, KWT_VTN_TOKEN, KWT_PROGRAM_ID } = process.env
  if (KWT_VTN_URL && !KWT_PROGRAM_ID) throw new Error('Set KWT_PROGRAM_ID to the VTN program')
  const sites = values.sites ? JSON.parse(readFileSync(values.sites, 'utf8')) : [
    { site: 1, layout: Layout.Express, utc_offset_seconds: -28800, random_faults: true },
    { site: 2, layout: Layout.FirstStreet, utc_offset_seconds: -28800, random_faults: true },
  ]
  mkdirSync(values.state, { recursive: true, mode: 0o700 })
  const file = join(values.state, 'network.json')
  const online = openNetwork({
    sites, code: values.code, version: values.protocol, program: KWT_PROGRAM_ID,
    csms: KWT_CSMS_URL && { url: peerUrl(KWT_CSMS_URL, 'ws'), token: KWT_CSMS_BEARER },
    vtn: KWT_VTN_URL && { url: peerUrl(KWT_VTN_URL, 'http'), token: KWT_VTN_TOKEN },
    ocpiUrl: values['ocpi-url'],
    log: values.log ? (...row) => console.log(...row) : undefined,
  }, file)
  const game = await serve(directory, { host: online, port: Number(values.port) })
  const ocpi = KWT_OCPI_TOKEN &&
    await serveOcpi(online, { token: KWT_OCPI_TOKEN, port: Number(values['ocpi-port']) })
  console.log('Game: http://127.0.0.1:' + game.address().port + '/?network')
  if (ocpi) console.log('OCPI: http://127.0.0.1:' + ocpi.address().port + '/ocpi/versions')
  const clock = setInterval(() => online.wake(Date.now()), 100)
  const saves = setInterval(() => {
    try {
      online.save(file)
    } catch (error) {
      console.error('Not saved: ' + error)
    }
  }, SAVE_MS)
  process.once('SIGINT', async () => {
    clearInterval(clock)
    clearInterval(saves)
    await online.close()
    online.save(file)
    process.exit()
  })
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main()
