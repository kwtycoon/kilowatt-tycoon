import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { once } from 'node:events'
import { readFileSync } from 'node:fs'
import { createServer, request } from 'node:https'
import { CommandStatus, OcpiMethod } from '@kwt/host/contract'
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
    this.group = group
    this.routes = routes
    this.grant = routes.open('interop', 'kit', endpoint, group.cpo)
    const { endpoints, version } = await this.peer.call(this.port)
    assert.equal(version, '2.3.0')
    assert.equal(endpoints.length, 8)
    assert.ok(this.outbound)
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
    assert.equal(headers.authorization, auth(this.outbound ? 'test-token-b' : 'test-token-a'))
    const body = await readJSON(req)
    const message = { method, request_id, path, query, body }
    let response
    if (path === '2.3.0/credentials') {
      assert.equal(method, 'POST')
      assert.equal(body.url, this.base + '/versions')
      assert.equal(body.roles[0].role, 'EMSP')
      response = JSON.parse(this.group.cpo.credentials(JSON.stringify(message), !!this.outbound, 'test-token-b'))
      assert.equal(response.body.status_code, 1000)
      this.outbound = body.token
      const versions = await this.send(body.url)
      const details = await this.send(versions.data.find(v => v.version === '2.3.0').url)
      this.modules = new Map(details.data.endpoints.filter(e => e.role === 'RECEIVER')
        .map(e => [e.identifier, e.url]))
    } else {
      if (path !== 'versions' && path !== '2.3.0') {
        assert.ok(this.outbound)
        assert.equal(headers['ocpi-from-party-id'], 'ABC')
        if (query.limit) this.pages.push([path, query.offset ?? 0])
      }
      response = this.routes.receive(this.grant, endpoint, message)
      if (path.endsWith('/STOP_SESSION')) this.stop = { message, response }
    }
    res.writeHead(response.status, { 'Content-Type': 'application/json', 'X-Request-ID': request_id,
      'X-Correlation-ID': correlation, ...response.headers })
    res.end(JSON.stringify(response.body))
  }

  async send(url, delivery) {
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
    assert.ok(res.statusCode >= 200 && res.statusCode < 300 && result?.status_code === 1000,
      JSON.stringify([res.statusCode, url, result]))
    assert.equal(res.headers['x-correlation-id'], correlation)
    return result
  }

  async flush() {
    const { cpo, company } = this.group
    cpo.sync(company)
    for (const { id } of this.group.take(cpo)) {
      const outcome = this.group.execute(cpo, id, true)
      assert.notEqual(outcome.status, CommandStatus.Rejected)
      this.group.complete(cpo, id)
    }
    for (const delivery of this.routes.deliveries(this.grant)) {
      const { message } = delivery
      const [module, ...rest] = message.path.split('/')
      const url = message.path.startsWith('https://') ? message.path : [this.modules.get(module), ...rest].join('/')
      const result = await this.send(url, message)
      this.routes.acknowledge(this.grant, delivery, result)
    }
  }

  call(op, session) {
    return this.peer.call({ op, session })
  }

  async close() {
    this.routes?.close(this.grant)
    this.server.close()
    await this.peer.close()
  }
}
