// Filesystem-free object API shared by Node and worker hosts. The Wasm
// bindings remain available for callers that already hold serialized JSON.
import { GameCompany, OcpiCpo, OcppStation } from './kwt_host.js'
import { encode } from './encode.mjs'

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

export function executeGame(company, command) {
  return JSON.parse(company.execute(encode(command)))
}

// Private host decision only. Never pass untrusted page messages here.
export function operate(company, operation) {
  const command = { type: 'operate', network_id: company.network_id(), operation }
  return JSON.parse(company.operate(encode(command)))
}

export function createStation(company, charger, version) {
  if (typeof version !== 'string') throw new TypeError('Expected an OCPP version')
  return new OcppStation(company, encode(charger), version)
}

export function createCpo(company, config = {}) {
  return new OcpiCpo(company, encode(config))
}

export function handleOcpi(cpo, request) {
  return JSON.parse(cpo.handle_request(encode(request)))
}
