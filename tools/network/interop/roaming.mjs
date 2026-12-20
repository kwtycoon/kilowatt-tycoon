import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { once } from 'node:events'
import { readFileSync } from 'node:fs'
import { createServer, request } from 'node:https'
import { CommandStatus, importOcpiTokens, OcpiMethod } from '@kwt/host/node'
import { Peer } from './peer.mjs'

const auth = token => 'Token ' + Buffer.from(token).toString('base64')
const ca = readFileSync('ca.pem')
const headers = {
  'OCPI-from-country-code': 'NL', 'OCPI-from-party-id': 'TNM',
  'OCPI-to-country-code': 'DE', 'OCPI-to-party-id': 'ABC',
}
const endpoint = 'OCPI-E01'

async function readJSON(source) {
  let raw = ''
  for await (const chunk of source) raw += chunk
  return raw ? JSON.parse(raw) : null
}

// Local host duties. The package owns the OCPI projection and command queue.
// Only the fixed loopback peer can register. No secrets enter the checkpoint.
export class Roaming {
  constructor(executable) {
    this.peer = new Peer(executable)
    this.server = createServer({ key: readFileSync('key.pem'), cert: readFileSync('cert.pem') },
      (req, res) => this.handle(req, res))
    this.pages = []
    this.authorizations = []
  }

  async start() {
    this.server.listen(0, '127.0.0.1')
    await once(this.server, 'listening')
    this.port = this.server.address().port
    this.url = 'https://127.0.0.1:' + this.port + '/ocpi'
    const { base, callbacks } = await this.peer.read()
    assert.match(base, /^https:\/\/127\.0\.0\.1:\d+$/)
    this.base = base
    this.callbacks = callbacks
  }

  async register(group, routes) {
    this.routes = routes
    this.attach(group)
    const { endpoints, version } = await this.peer.call(this.port)
    assert.equal(version, '2.3.0')
    assert.equal(endpoints.length, 8)
    assert.ok(this.outbound)
  }

  attach(group) {
    this.group = group
    this.grant = this.routes.open('interop', 'kit', endpoint, group.cpo)
  }

  async handle(req, res) {
    const { method, headers } = req
    const url = new URL(req.url, this.url)
    assert.ok(url.href.startsWith(this.url + '/'))
    const path = url.pathname.slice('/ocpi/'.length)
    const query = Object.fromEntries(url.searchParams)
    for (const key of ['limit', 'offset', 'duration']) if (key in query) query[key] = Number(query[key])
    const request_id = headers['x-request-id']
    const correlation = headers['x-correlation-id']
    assert.ok(request_id && correlation)
    assert.ok(headers.authorization === auth(this.inbound ?? 'test-token-a'), 'Wrong credential')
    const body = await readJSON(req)
    const message = { method, request_id, path, query, body }
    let response
    if (path === '2.3.0/credentials') {
      const token = method === 'PUT' ? 'test-token-rotated' : (this.inbound ?? 'test-token-b')
      response = JSON.parse(this.group.cpo.credentials(JSON.stringify(message), !!this.outbound, token))
      assert.equal(response.body.status_code, 1000)
      if (method === 'POST' || method === 'PUT') {
        assert.equal(body.url, this.base + '/versions')
        assert.equal(body.roles[0].role, 'EMSP')
        this.outbound = body.token
        const versions = await this.send(body.url)
        const details = await this.send(versions.data.find(v => v.version === '2.3.0').url)
        this.modules = new Map(details.data.endpoints.map(e => [e.role + '/' + e.identifier, e.url]))
        this.inbound = token
      } else if (method === 'DELETE') {
        this.routes.close(this.grant)
        this.modules.clear()
        this.outbound = this.inbound = undefined
      }
    } else {
      if (path !== 'versions' && path !== '2.3.0') {
        assert.ok(this.outbound)
        assert.equal(headers['ocpi-from-country-code'], 'DE')
        assert.equal(headers['ocpi-from-party-id'], 'ABC')
        assert.equal(headers['ocpi-to-country-code'], 'NL')
        assert.equal(headers['ocpi-to-party-id'], 'TNM')
        if (query.limit) this.pages.push([path, query.offset ?? 0])
      }
      response = this.routes.receive(this.grant, endpoint, message)
      if (path.endsWith('/STOP_SESSION')) this.stop = { message, response }
    }
    res.writeHead(response.status, { 'Content-Type': 'application/json', 'X-Request-ID': request_id,
      'X-Correlation-ID': correlation, ...response.headers })
    res.end(JSON.stringify(response.body))
  }

  async send(url, delivery, responseHeaders) {
    assert.equal(new URL(url).origin, this.base)
    const id = randomUUID()
    const correlation = randomUUID()
    const req = request(url, {
      ca, method: delivery?.method ?? OcpiMethod.Get,
      headers: { Authorization: auth(this.outbound), 'X-Request-ID': id,
        'X-Correlation-ID': correlation, 'Content-Type': 'application/json', ...(delivery ? headers : {}) },
      signal: AbortSignal.timeout(10000),
    })
    const waiting = once(req, 'response')
    req.end(JSON.stringify(delivery?.body))
    const [res] = await waiting
    const result = await readJSON(res)
    const token = delivery?.path.startsWith('tokens/')
    if (token) this.authorizations.push({ path: delivery.path, status: result?.status_code })
    assert.ok(res.statusCode >= 200 && res.statusCode < 300 &&
      (result?.status_code === 1000 || (token && result?.status_code === 2004)),
      JSON.stringify([res.statusCode, url, result]))
    assert.equal(res.headers['x-correlation-id'], correlation)
    responseHeaders?.(res.headers)
    return result
  }

  async pullTokens() {
    let url = new URL(this.modules.get('SENDER/tokens'))
    url.searchParams.set('limit', 1)
    let updated = 0
    const seen = new Set()
    while (url) {
      assert.ok(!seen.has(url.href))
      seen.add(url.href)
      let next
      const result = await this.send(url, { path: 'tokens', method: OcpiMethod.Get }, headers => {
        const link = headers.link?.match(/<([^>]+)>;\s*rel="?next"?/)
        if (link) next = new URL(link[1])
      })
      assert.ok(result.data.length <= 1)
      updated += importOcpiTokens(this.group.cpo, { country_code: 'DE', party_id: 'ABC' }, result.data)
      url = next
    }
    return updated
  }

  async flush() {
    const { cpo, company } = this.group
    cpo.sync(company)
    for (const { id } of this.group.take(cpo)) {
      const outcome = this.group.execute(cpo, id, true)
      assert.notEqual(outcome.status, CommandStatus.Rejected)
      this.group.complete(cpo, id)
    }
    cpo.sync(company)
    for (const delivery of this.routes.deliveries(this.grant)) {
      const { message } = delivery
      const [module, ...rest] = message.path.split('/')
      const role = ['tokens', 'chargingprofiles'].includes(module) ? 'SENDER' : 'RECEIVER'
      const url = message.path.startsWith('https://') ? message.path :
        [this.modules.get(role + '/' + module), ...rest].join('/')
      const result = await this.send(url, message)
      this.routes.acknowledge(this.grant, delivery, result)
    }
  }

  call(op, session, params) {
    return this.peer.call({ op, session, ...params })
  }

  async close() {
    this.routes?.close(this.grant)
    this.server.close()
    await this.peer.close()
  }
}
