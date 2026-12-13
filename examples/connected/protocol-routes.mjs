// One CSMS and one eMSP can serve multiple networks. The caller supplies
// identities from authenticated connections and trusted provisioning.
// This example never accepts grants in a request body or sends HTTP itself.
import { encode } from '../encode.mjs'
import { handleOcpi } from '../sdk.mjs'

export class ProtocolRoutes {
  #networks = new Map()
  #current = new Map()

  constructor(assignments) {
    const codes = new Set()
    for (const { network, code, csms, emsp, callbacks } of assignments) {
      if (!network || !csms || !emsp || typeof code !== 'string' || !/^[A-Z0-9]{3}$/.test(code) ||
          this.#networks.has(network) || codes.has(code)) {
        throw new Error('Missing or duplicate network assignment')
      }
      const allowed = new Set(callbacks)
      for (const callback of allowed) {
        const url = new URL(callback)
        if (url.protocol !== 'https:' || url.username || url.password || url.hash || url.href !== callback) {
          throw new Error('Require canonical HTTPS callback destinations')
        }
      }
      codes.add(code)
      this.#networks.set(network, { code, csms, emsp, allowed })
    }
  }

  // Bind a socket or authenticated HTTP session to a specific adapter.
  // A new connection supersedes the previous grant for this endpoint.
  // A charger without power or a radio link can't have a connection.
  open(network, peer, endpoint, adapter) {
    const row = this.#networks.get(network)
    const id = JSON.parse(adapter.identity())
    if (!row || id.network_id !== network) throw new Error('Wrong network')
    const station = id.charger
    const expected = station
      ? 'OCPP-' + row.code + '-' + station.location + '-' + station.serial
      : 'OCPI-' + row.code
    if (endpoint !== expected || peer !== (station ? row.csms : row.emsp)) throw new Error('Wrong peer or endpoint')
    if (station ? adapter.is_retired() : id.network_code !== row.code) throw new Error('Inactive endpoint')
    if (station && !adapter.reachable()) throw new Error('Offline endpoint')
    const grant = Object.freeze({ network, peer, endpoint, protocol: id.protocol })
    this.#current.set(endpoint, { grant, adapter, station, allowed: row.allowed })
    return grant
  }

  close(grant) {
    if (this.#current.get(grant.endpoint)?.grant === grant) this.#current.delete(grant.endpoint)
  }

  #resolve(grant, endpoint) {
    const route = this.#current.get(endpoint)
    if (!route || route.grant !== grant) throw new Error('Expired grant or wrong endpoint')
    return route
  }

  receive(grant, endpoint, message) {
    const { station, adapter, allowed } = this.#resolve(grant, endpoint)
    if (station) {
      // A sold charger takes no more calls, only answers to its last ones.
      if (adapter.is_retired() && message[0] === 2) throw new Error('Expired grant or wrong endpoint')
      return adapter.receive(encode(message))
    }
    for (const url of [message.body?.response_url, message.query?.response_url]) {
      if (url !== undefined && !allowed.has(url)) throw new Error('Unapproved callback')
    }
    return handleOcpi(adapter, message)
  }

  // Persist the endpoint with each delivery. The counter alone can be
  // identical on other adapters. Resolve logical paths at the paired peer.
  deliveries(grant) {
    const { station, adapter, allowed } = this.#resolve(grant, grant.endpoint)
    if (station) throw new Error('Expected an OCPI endpoint')
    return JSON.parse(adapter.take_outbound()).map(message => {
      if (message.path.includes('://') && !allowed.has(message.path)) throw new Error('Unapproved callback')
      return { endpoint: grant.endpoint, message }
    })
  }

  acknowledge(grant, { endpoint, message }, response) {
    const { station, adapter } = this.#resolve(grant, endpoint)
    if (station) throw new Error('Expected an OCPI endpoint')
    adapter.receive_response(BigInt(message.id), encode(response))
  }
}
