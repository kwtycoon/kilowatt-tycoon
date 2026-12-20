// Private Node host. Keep the company, its adapters and the requests delivered
// to this host in one record. The application supplies storage and authority.
import { createHash } from 'node:crypto'
import {
  CommandStatus, createCpo, createStation, GameCompany, OcpiCpo, OcppStation,
  OcppVersion, readEquipment, release_manifest,
} from './runtime.mjs'

const checksum = text => createHash('sha256').update(text).digest('hex')

export class ProtocolGroup {
  #handoffs

  constructor(company, stations, cpo) {
    if (!(cpo instanceof OcpiCpo) || !Array.isArray(stations) ||
        !stations.every(station => station instanceof OcppStation)) {
      throw new TypeError('Expected OCPP stations and one OCPI CPO')
    }
    const network = company.network_id()
    const cabinets = new Set()
    for (const endpoint of [...stations, cpo]) {
      const { network_id, charger } = JSON.parse(endpoint.identity())
      if (network_id !== network) throw new Error('Adapter belongs to another network')
      if (!charger) continue
      const key = charger.location + '/' + charger.serial
      if (cabinets.has(key)) throw new Error('Duplicate OCPP station for cabinet ' + key)
      cabinets.add(key)
    }
    this.company = company
    this.stations = Object.freeze([...stations])
    this.cpo = cpo
    this.endpoints = Object.freeze([...stations, cpo])
    // IDs are unique within an adapter only. An outstanding command and its
    // result stay together until the adapter accepts that result.
    this.#handoffs = new Map(this.endpoints.map(endpoint => [endpoint, new Map()]))
  }

  // The eMSP can operate alone or decide admissions while a CSMS meters
  // the same visits. Only create OCPP stations when a version is supplied.
  static attach(company, { ocpp, ocpi, admission = ocpp === undefined ? 'ocpi' : 'ocpp', ...unknown }) {
    if (Object.keys(unknown).length) throw new TypeError('Unknown protocol option: ' + Object.keys(unknown)[0])
    if (ocpp === undefined && ocpi === undefined) throw new TypeError('Expected OCPI or OCPP options')
    if (ocpp !== undefined && !Object.values(OcppVersion).includes(ocpp)) throw new TypeError('Unsupported OCPP version')
    if (!['ocpi', 'ocpp'].includes(admission) || (admission === 'ocpp' && ocpp === undefined)) {
      throw new TypeError('Expected an attached admission authority')
    }
    const stations = []
    let cpo
    try {
      if (ocpp !== undefined) {
        for (const { id } of readEquipment(company)) {
          const station = createStation(company, id, ocpp)
          stations.push(station)
          if (admission === 'ocpi') station.external_admission(true)
        }
      }
      cpo = createCpo(company, ocpi)
      return new ProtocolGroup(company, stations, cpo)
    } catch (error) {
      cpo?.free()
      for (const station of stations) station.free()
      throw error
    }
  }

  sync() {
    for (const endpoint of this.endpoints) endpoint.sync(this.company)
  }

  #pending(endpoint) {
    const pending = this.#handoffs.get(endpoint)
    if (!pending) throw new Error('Unknown adapter')
    for (const { id, command } of JSON.parse(endpoint.take_commands())) {
      pending.set(id, { id, command })
    }
    if (pending.size) {
      const live = new Set(JSON.parse(endpoint.pending_commands()))
      for (const id of pending.keys()) if (!live.has(id)) pending.delete(id)
    }
    return pending
  }

  // Inspection must never change the command that will be authorized,
  // checkpointed and executed. Keep the original and serialized reply private.
  take(endpoint) {
    return Array.from(this.#pending(endpoint).values(), ({ id, command, outcome }) => {
      const copy = { id, command: structuredClone(command) }
      if (outcome !== undefined) copy.outcome = JSON.parse(outcome)
      return copy
    })
  }

  // Call only after checking the authenticated peer, endpoint and scope.
  // A resumed host with a recorded outcome returns it without executing again.
  execute(endpoint, id, allowed) {
    if (!this.#handoffs.has(endpoint)) throw new Error('Unknown adapter')
    endpoint.sync(this.company)
    const request = this.#pending(endpoint).get(id)
    if (!request) throw new Error('Unknown or expired command')
    if (request.outcome === undefined) {
      if (allowed === true) {
        request.outcome = this.company.operate(JSON.stringify(request.command))
      } else {
        const { tick, event_cursor } = JSON.parse(this.company.advance(0))
        request.outcome = JSON.stringify({ tick, event_cursor, status: CommandStatus.Rejected, reason: 'denied' })
      }
    }
    return JSON.parse(request.outcome)
  }

  complete(endpoint, id) {
    const pending = this.#handoffs.get(endpoint)
    const request = pending?.get(id)
    if (!request?.outcome) throw new Error('Missing command outcome')
    endpoint.command_result(BigInt(id), request.outcome)
    pending.delete(id)
  }

  // Store the returned string atomically. The checksum detects accidentally
  // mixed records. Keep access control and integrity protection in host storage.
  checkpoint(privateState) {
    this.sync()
    const adapters = this.endpoints.map(endpoint => {
      const commands = [...this.#pending(endpoint).values()]
      if (commands.length !== JSON.parse(endpoint.pending_commands()).length) {
        throw new Error('A command was handed off outside this group')
      }
      return { state: endpoint.checkpoint(this.company), commands }
    })
    const body = JSON.stringify({
      manifest: release_manifest(), company: this.company.checkpoint(), adapters, privateState,
    })
    return JSON.stringify({ body, sha256: checksum(body) })
  }

  static restore(saved) {
    const { body, sha256 } = JSON.parse(saved)
    if (checksum(body) !== sha256) throw new Error('Inconsistent checkpoint group')
    const { manifest, company: data, adapters, privateState } = JSON.parse(body)
    if (manifest !== release_manifest()) throw new Error('Incompatible checkpoint group')
    const company = GameCompany.restore(data)
    const endpoints = []
    try {
      for (const [i, adapter] of adapters.entries()) {
        const Type = i === adapters.length - 1 ? OcpiCpo : OcppStation
        const endpoint = Type.restore(company, adapter.state)
        endpoints.push(endpoint)
        const ids = JSON.parse(endpoint.pending_commands())
        if (ids.length !== adapter.commands.length || ids.some((id, j) => id !== adapter.commands[j].id)) {
          throw new Error('Inconsistent command handoff')
        }
      }
      const group = new ProtocolGroup(company, endpoints.slice(0, -1), endpoints.at(-1))
      for (const [i, endpoint] of endpoints.entries()) {
        const pending = group.#handoffs.get(endpoint)
        for (const command of adapters[i].commands) pending.set(command.id, command)
      }
      return { group, privateState }
    } catch (error) {
      for (const endpoint of endpoints) endpoint.free()
      company.free()
      throw error
    }
  }

  free() {
    for (const endpoint of this.endpoints) endpoint.free()
    this.company.free()
  }
}
