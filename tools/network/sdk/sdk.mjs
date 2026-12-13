// Filesystem-free object API shared by Node and worker hosts. The Wasm
// bindings remain available for callers that already hold serialized JSON.
import { fault_catalog, GameCompany, OcpiCpo, OcppStation, OpenAdrVen, vehicle_catalog } from './kwt_host.js'
import { OcpiCommand, OcpiMethod, OcpiModule, OcpiStatus, OperationKind, ResetMode } from './contract.mjs'
import { encode } from './encode.mjs'

// Report storage outcomes separately from the simulation and player grants.
export const HostSaveState = Object.freeze({ Failed: 'failed', Retrying: 'retrying', Stored: 'stored' })

export function createCompany({ networkId, sites, nowMs, epoch, ...unknown }) {
  if (Object.keys(unknown).length) throw new TypeError('Unknown company option: ' + Object.keys(unknown)[0])
  if (typeof networkId !== 'string' || !Array.isArray(sites)) throw new TypeError('Expected networkId and sites')
  if (epoch !== undefined) {
    if (nowMs !== undefined || typeof epoch !== 'string') throw new TypeError('Supply either epoch or nowMs')
    return GameCompany.with_epoch(networkId, epoch, encode(sites))
  }
  const now = nowMs === undefined ? Date.now() : nowMs
  if (!Number.isSafeInteger(now)) throw new RangeError('Expected an integer nowMs')
  return GameCompany.live(networkId, now, encode(sites))
}

export function readEquipment(company) {
  return JSON.parse(company.equipment())
}

export function readClock(company) {
  return JSON.parse(company.clock())
}

export function readReport(company) {
  return JSON.parse(company.business_report())
}

export function configureScenario(company, scenario) {
  company.configure_scenario(encode(scenario))
}

// Every vehicle model KWT simulates, with the connectors it takes and the
// stops its drivers make. Needs no company.
export function readVehicleCatalog() {
  return JSON.parse(vehicle_catalog())
}

// Every fault kind: what it stops, how it clears and how OCPP reports it.
// Read from KWT's fault table. Needs no company.
export function readFaultCatalog() {
  return JSON.parse(fault_catalog())
}

// Every charger with a fault now, without advancing the company.
export function readFaults(company) {
  return JSON.parse(company.active_faults())
}

// Trusted host only. The car drives in during the step that ends at
// arrival.tick. KWT moves, parks, plugs and charges it. Fields left out are
// chosen by KWT, and an applied outcome's arrival holds the driver it sends.
// A refusal reason is an ArrivalRefusal.
export function dispatchDriver(company, arrival) {
  return JSON.parse(company.dispatch_driver(encode(arrival)))
}

// Trusted host only. The fault happens in the step that ends at tick, as a
// normal fault of its type. A refusal reason is a FaultRefusal.
export function injectFault(company, { tick, charger, fault, ...unknown }) {
  if (Object.keys(unknown).length) throw new TypeError('Unknown fault option: ' + Object.keys(unknown)[0])
  return JSON.parse(company.inject_fault(encode({ tick, charger, fault })))
}

function tickNumber(value, name) {
  if (!Number.isSafeInteger(value) || value < 0) throw new RangeError('Expected ' + name)
  return value
}

function visitWindow(window) {
  if (window === undefined) return undefined
  if (!Array.isArray(window) || window.length !== 2) throw new TypeError('Expected a [from, to] window')
  return [tickNumber(window[0], 'window ticks'), tickNumber(window[1], 'window ticks')]
}

// Trusted host only. Send the network technician to an open incident, as
// listed in a snapshot's sites[].incidents. KWT plans the travel and repair.
// Without a window the visit is booked within the next day. A refusal reason
// is a RepairRefusal.
export function dispatchTechnician(company, { charger, incident, priority = 1, window, ...unknown }) {
  if (Object.keys(unknown).length) throw new TypeError('Unknown dispatch option: ' + Object.keys(unknown)[0])
  tickNumber(incident, 'an incident number')
  if (!Number.isInteger(priority) || priority < 0 || priority > 255) throw new RangeError('Expected a priority from 0 to 255')
  return JSON.parse(company.schedule_repair(encode({ charger, incident, priority, window: visitWindow(window) })))
}

// Approve only the snapshot entry shown to the operator. Rust compares
// both the order revision and the estimate, just as for the game UI.
export function approveReturnVisit(company, { charger, visit, window, ...unknown }) {
  if (Object.keys(unknown).length) throw new TypeError('Unknown approval option: ' + Object.keys(unknown)[0])
  if (!visit || typeof visit !== 'object' || Array.isArray(visit)) throw new TypeError('Expected a return visit')
  tickNumber(visit.incident, 'an incident number')
  tickNumber(visit.revision, 'a revision')
  if (!Number.isSafeInteger(visit.estimated_cents)) throw new RangeError('Expected a return visit estimate in cents')
  return JSON.parse(company.approve_return_visit(encode({ charger, visit, window: visitWindow(window) })))
}

// Trusted host only. With no mode this is the player's restart: soft, or
// hard where the fault needs it. A ResetMode power cycles the controller.
export function restartCharger(company, charger, mode) {
  if (mode === undefined) return operate(company, { kind: OperationKind.Reset, charger })
  if (!Object.values(ResetMode).includes(mode)) throw new TypeError('Expected a ResetMode')
  return operate(company, { kind: OperationKind.PowerCycle, charger, mode })
}

export function pollPlayer(company, token, nowMs, request = {}) {
  return JSON.parse(company.poll_player(token, nowMs, encode(request)))
}

export function executeGame(company, command) {
  return JSON.parse(company.execute(encode(command)))
}

// Private host decision only. Never pass untrusted page messages here.
export function operate(company, operation) {
  const command = { type: 'operate', network_id: company.network_id(), operation }
  return JSON.parse(company.operate(encode(command)))
}

// Open or close one charger's breaker. The OCPP station follows on its next sync.
export function setBreaker(company, charger, open) {
  return operate(company, { kind: OperationKind.Breaker, charger, open })
}

// Open or close a location's main breaker. Closing it leaves open branches off.
export function setMainBreaker(company, location, open) {
  return operate(company, { kind: OperationKind.MainBreaker, location, open })
}

export function createStation(company, charger, version) {
  if (typeof version !== 'string') throw new TypeError('Expected an OCPP version')
  return new OcppStation(company, encode(charger), version)
}

export function sendOcpp(station, action, payload) {
  if (typeof action !== 'string') throw new TypeError('Expected an OCPP action')
  return station.send(action, encode(payload))
}

export function receiveOcpp(station, frame) {
  station.receive(encode(frame))
}

export function takeOcpp(station) {
  return station.take_outbound().map(text => JSON.parse(text))
}

export function createCpo(company, config = {}) {
  return new OcpiCpo(company, encode(config))
}

export function createVen(company, config) {
  return new OpenAdrVen(company, encode(config))
}

export function ocpiCommand(action, requestId, body) {
  if (!Object.values(OcpiCommand).includes(action)) throw new TypeError('Unknown OCPI command')
  return { method: OcpiMethod.Post, path: OcpiModule.Commands + '/' + action, request_id: requestId, body }
}

export function handleOcpi(cpo, request) {
  return JSON.parse(cpo.handle_request(encode(request)))
}

// Local reads for an embedding host. For a peer redirect HTTP through its
// authenticated route and forward the complete response, including headers.
export function readOcpiPage(cpo, module, query = {}) {
  if (![OcpiModule.Locations, OcpiModule.Tariffs, OcpiModule.Sessions, OcpiModule.Cdrs].includes(module)) {
    throw new TypeError('Expected an OCPI collection')
  }
  const { body, headers } = handleOcpi(cpo, { method: OcpiMethod.Get, path: module, query })
  if (body.status_code !== OcpiStatus.Success) throw new Error(body.status_message)
  const limit = Number(headers['X-Limit'])
  return { items: body.data, total: Number(headers['X-Total-Count']), limit,
    nextOffset: headers.Link ? (query.offset ?? 0) + limit : null }
}

function segment(id) {
  if (typeof id !== 'string' || !id.trim() || id === '.' || id === '..') {
    throw new TypeError('Expected an OCPI identifier')
  }
  return encodeURIComponent(id)
}

export function ocpiToken(method, token, patch) {
  const path = [OcpiModule.Tokens, ...[token.country_code, token.party_id, token.uid].map(segment)].join('/')
  const request = { method, path, query: { type: token.type } }
  if (method === OcpiMethod.Put) return { ...request, body: token }
  if (method === OcpiMethod.Get) return request
  if (method === OcpiMethod.Patch && patch?.last_updated) return { ...request, body: patch }
  throw new TypeError('Expected GET, PUT or a dated token PATCH')
}

export function ocpiChargingPreferences(requestId, sessionId, body) {
  const path = [OcpiModule.Sessions, segment(sessionId), 'charging_preferences'].join('/')
  return { method: OcpiMethod.Put, path, request_id: requestId, body }
}

export function ocpiChargingProfile(method, requestId, sessionId, params) {
  const request = { method, path: OcpiModule.ChargingProfiles + '/' + segment(sessionId), request_id: requestId }
  if (method === OcpiMethod.Put) return { ...request, body: params }
  if ([OcpiMethod.Get, OcpiMethod.Delete].includes(method)) return { ...request, query: params }
  throw new TypeError('Expected GET, PUT or DELETE for a charging profile')
}

export function importOcpiTokens(cpo, owner, page) {
  return cpo.import_tokens(owner.country_code, owner.party_id, encode(page))
}

export function bindOcpiToken(cpo, token, visit) {
  if (visit === null) return cpo.unbind_token(encode(token))
  cpo.bind_token(encode(token), visit)
}

export function authorizeOcpi(cpo, attempt, token) {
  cpo.authorize(encode(attempt), encode(token))
}
