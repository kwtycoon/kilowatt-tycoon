// Shared by the game launcher and the optional read-only adapter.
import layouts from './layouts.json' with { type: 'json' }
import { id, keyed, number, record, SiteError, time } from './contract.js'
import { faultFor } from './faults.js'
import { reading } from './power.js'
export { layouts }

export function autoLayout(location, rows, warnings = []) {
  if (location.parking_type === 'ON_STREET') return 'curbside'
  const kinds = new Set(rows.map(row => row.vehicle_type).filter(Boolean))
  const specialty = [
    ['marina', ['speedboat', 'camper_van']],
    ['frostpeak', ['snowmobile']],
    ['dirtworks', ['haul_truck', 'wheel_loader', 'excavator', 'bulldozer']],
    ['scooter-alley', ['scooter', 'motorcycle']],
  ].find(([, fleet]) => kinds.size && [...kinds].every(k => fleet.includes(k)))?.[0]
  if (specialty) {
    if (rows.length <= layouts.find(entry => entry.id === specialty).sample) return specialty
    warnings.push({ code: 'LAYOUT_FALLBACK', field: '/layout' })
  }
  if (location.publish === true && rows.some(r => r.dc) && (kinds.has('semi') ||
      rows.some(r => r.leads.includes('MCS')))) return 'quick-charge'
  if (['bus', 'semi', 'tractor'].some(k => kinds.has(k))) return 'fleet-depot'
  return rows.length && rows.every(r => r.dc) ? 'quick-charge' : 'first-street'
}

export function publicSite({ id: key, name, layout = 'first-street', hero = 'Mallard', pads = [], transformer_kva, traffic = 'low' }) {
  id(key, '/location/id')
  id(name, '/location/name')
  if (!layouts.some(entry => entry.id === layout)) throw new SiteError('INVALID_LAYOUT', '/layout', 'Invalid layout')
  if (!['Ant', 'Mallard', 'Raccoon'].includes(hero)) throw new SiteError('INVALID_HERO', '/hero', 'Invalid hero')
  if (!Array.isArray(pads) || pads.some(pad => !Array.isArray(pad) || pad.length !== 2 ||
      !pad.every(n => Number.isSafeInteger(n) && n >= 0 && n <= 2147483647)) ||
      new Set(pads.map(String)).size !== pads.length) throw new SiteError('INVALID_PADS', '/pads', 'Invalid charger pads')
  if (transformer_kva !== undefined) number(transformer_kva, '/transformer_kva', true)
  if (!['off', 'low', 'medium', 'high'].includes(traffic)) throw new SiteError('INVALID_TRAFFIC', '/traffic', 'Invalid traffic level')
  return { id: key, name, layout, hero, pads, transformer_kva, traffic }
}

function owner(object, path) {
  return JSON.stringify([id(object.country_code, path + '/country_code'), id(object.party_id, path + '/party_id')])
}

function unique(items, field, path) {
  if (!Array.isArray(items)) throw new SiteError('INVALID_INVENTORY', path, 'Incomplete inventory')
  const result = new Map()
  for (const [index, item] of items.entries()) {
    const base = path + '/' + index
    const key = id(record(item, base)[field], base + '/' + field)
    if (result.has(key)) throw new SiteError('DUPLICATE_ID', base + '/' + field, 'Duplicate identifier')
    result.set(key, { item, base })
  }
  return result
}

function soc(periods = [], path) {
  if (!Array.isArray(periods)) throw new SiteError('INVALID_SNAPSHOT', path)
  let latest = -Infinity, value = null
  for (const [i, period] of periods.entries()) {
    const field = path + '/' + i
    const start = time(record(period, field).start_date_time, field + '/start_date_time')
    if (!Array.isArray(period.dimensions)) throw new SiteError('INVALID_SNAPSHOT', field + '/dimensions')
    for (const [j, dimension] of period.dimensions.entries()) {
      const entry = field + '/dimensions/' + j
      if (record(dimension, entry).type !== 'STATE_OF_CHARGE') continue
      const volume = number(dimension.volume, entry + '/volume')
      if (volume == null || volume > 100) throw new SiteError('INVALID_SOC', entry + '/volume', 'Invalid SOC')
      if (start >= latest) {
        value = volume
        latest = start
      }
    }
  }
  return value
}

function visits(location, sessions, evses, warnings) {
  if (!Array.isArray(sessions)) throw new SiteError('INVALID_SNAPSHOT', '/sessions', 'Incomplete sessions')
  const active = new Map(), seen = new Set()
  for (const [i, session] of sessions.entries()) {
    const path = '/sessions/' + i
    if (id(record(session, path).status, path + '/status') !== 'ACTIVE') continue
    const key = id(session.evse_uid, path + '/evse_uid')
    const sessionKey = id(session.id, path + '/id')
    if (owner(session, path) !== owner(location, '/location') ||
        id(session.location_id, path + '/location_id') !== id(location.id) ||
        key === '#NA' || evses.get(key)?.item.status?.toUpperCase() === 'REMOVED') {
      warnings.push({ code: 'SESSION_UNRESOLVED', field: path })
      continue
    }
    if (!evses.has(key) || active.has(key) || seen.has(sessionKey)) {
      throw new SiteError('AMBIGUOUS_SESSION', path + '/evse_uid', 'Ambiguous session')
    }
    seen.add(sessionKey)
    active.set(key, { session, sessionKey, path })
  }
  return active
}

const occupied = ['CHARGING', 'OCCUPIED', 'SUSPENDED', 'FINISHED']
const disabled = ['INOPERATIVE', 'UNAVAILABLE', 'UNKNOWN', 'RESERVED', 'BLOCKED', 'PLANNED']
function occupancy(raw, base, visit, kw, fault, warnings) {
  const field = base + '/status'
  let status = id(raw, field)
  if (fault) {
    if (fault.type === 'stuck_connector') {
      if (!visit) warnings.push({ code: 'SYNTHETIC_VISIT', field })
    } else if (visit) warnings.push({ code: 'SESSION_UNRESOLVED', field: visit.path })
    return 'OUTOFORDER'
  }
  if (status === 'AVAILABLE' && visit) {
    status = kw > 0 ? 'CHARGING' : 'OCCUPIED'
    warnings.push({ code: 'STATUS_CONFLICT', field })
  } else if (occupied.includes(status)) {
    if (!visit) warnings.push({ code: 'SYNTHETIC_VISIT', field })
    if (status !== 'CHARGING' && kw > 0) warnings.push({ code: 'STATUS_CONFLICT', field })
  } else if (status !== 'AVAILABLE' && !disabled.includes(status)) {
    throw new SiteError('INVALID_STATUS', field)
  }
  if (visit && !occupied.includes(status)) warnings.push({ code: 'SESSION_UNRESOLVED', field: visit.path })
  if (status === 'CHARGING' && kw == null) warnings.push({ code: 'SIMULATED_POWER', field })
  return status
}

function inventory(evse, base, visit, warnings) {
  const field = base + '/connectors'
  const items = unique(evse.connectors, 'id', field)
  if (!items.size) throw new SiteError('NO_CONNECTORS', field, 'No connectors')
  const lead = visit?.session.connector_id
  const selected = lead != null && lead !== '#NA' ? items.get(id(lead, visit.path + '/connector_id')) : null
  if (lead != null && lead !== '#NA' && !selected) {
    throw new SiteError('UNKNOWN_CONNECTOR', visit.path + '/connector_id', 'Unknown connector')
  }
  if (visit && !selected && items.size > 1) warnings.push({ code: 'ASSUMED_CONNECTOR', field })
  const connectors = [...items.values()].map(({ item, base }) => ({
    id: item.id,
    standard: id(item.standard, base + '/standard'),
    power_type: item.power_type == null ? undefined : id(item.power_type, base + '/power_type'),
    max_electric_power: number(item.max_electric_power, base + '/max_electric_power', true),
  }))
  const leads = connectors.map(c => c.standard)
  const capacity = Math.max(...connectors.map(c => c.max_electric_power))
  const head = selected ? evse.connectors.indexOf(selected.item) : null
  const dc = connectors.some(c => c.power_type === 'DC' ||
    (!c.power_type && (c.standard.includes('COMBO') || c.max_electric_power > 22000)))
  if (connectors.some(c => c.max_electric_power !== capacity)) warnings.push({ code: 'SHARED_RATING', field })
  return { connectors, leads, capacity, dc, head, standards: selected ? [leads[head]] : leads,
    lead_kw: selected ? connectors[head].max_electric_power / 1000 : null }
}

export function project(site, data, now = Date.now(), warnings = []) {
  const { location, sessions = [] } = data
  if (owner(location, '/location') !== owner(site, '/location') || id(location.id, '/location/id') !== id(site.id)) {
    throw new SiteError('WRONG_SITE', '/location', 'Unexpected location')
  }
  const evses = unique(location.evses, 'uid', '/location/evses')
  const active = visits(location, sessions, evses, warnings)
  const meters = keyed(data.meters, '/meters'), measurements = keyed(data.measurements, '/measurements')
  const vehicles = keyed(data.vehicles, '/vehicles'), limits = keyed(data.limits_kw, '/limits_kw')
  const faults = keyed(data.faults, '/faults')
  const rows = []
  for (const [key, { item: evse, base }] of evses) {
    if (id(evse.status, base + '/status') === 'REMOVED') continue
    const visit = active.get(key)
    const { session, sessionKey, path } = visit ?? {}
    const start = session?.start_date_time == null ? -Infinity : time(session.start_date_time, path + '/start_date_time')
    const { kw, measurement } = reading(meters.get(sessionKey), measurements.get(sessionKey), start, now, warnings)
    const equipment = inventory(evse, base, visit, warnings)
    const fault = faultFor(faults.get(key), id(evse.status), base + '/status', equipment, visit, warnings)
    faults.delete(key)
    const status = occupancy(evse.status, base, visit, kw, fault, warnings)
    const parked = occupied.includes(status) || fault?.type === 'stuck_connector'
    const { value: hint, path: field } = vehicles.get(sessionKey) ?? {}
    if (hint !== undefined && typeof hint !== 'string') record(hint, field)
    const vehicle = typeof hint === 'string' ? hint : hint?.type
    if (vehicle != null) id(vehicle, field)
    const capacity_kwh = number(hint?.capacity_kwh, field + '/capacity_kwh')
    const target_soc = number(hint?.target_soc, field + '/target_soc')
    if (capacity_kwh === 0 || target_soc > 100) throw new SiteError('INVALID_BATTERY', field, 'Invalid battery')
    const updated = session?.last_updated ?? evse.last_updated ?? location.last_updated ?? null
    if (updated !== null) time(updated, (session?.last_updated ? path : evse.last_updated ? base : '/location') + '/last_updated')
    const limit = limits.get(key)
    const limit_kw = number(limit?.value, limit?.path)
    if (limit && limit_kw == null) throw new SiteError('INVALID_NUMBER', limit.path)
    if (kw > Math.min(limit_kw ?? Infinity, equipment.lead_kw ?? equipment.capacity / 1000)) {
      warnings.push({ code: 'POWER_CAPPED', field: base })
    }
    rows.push({
      uid: evse.uid, status, ...equipment, base, fault, occupied: parked,
      limit_kw, session: session?.id ?? null, vehicle_type: parked ? vehicle ?? null : null,
      capacity_kwh, target_soc, kwh: number(session?.kwh, path + '/kwh'),
      soc: soc(session?.charging_periods, path + '/charging_periods'),
      kw, measurement, measured: kw == null ? null : measurement.measured_at, updated,
    })
    limits.delete(key)
  }
  for (const { path } of faults.values()) throw new SiteError('UNKNOWN_EVSE', path)
  for (const { path } of limits.values()) warnings.push({ code: 'UNMATCHED_LIMIT', field: path })
  return rows
}

// Presentation belongs to the host. Never derive identity from array order.
// Reserve configured slots even when that EVSE is temporarily absent.
export function placement(site) {
  const reserved = (site.bays ?? []).map(id)
  if (reserved.length !== new Set(reserved).size) throw Error('Duplicate bay binding')
  const slots = new Map(reserved.map((uid, i) => [uid, i + 1]))
  return rows => {
    const active = new Set(rows.map(row => id(row.uid)))
    for (const [key, slot] of slots) {
      if (slot > reserved.length && !active.has(key)) slots.delete(key)
    }
    const occupied = new Set(slots.values())
    let next = 1
    for (const key of [...active].sort()) {
      if (slots.has(key)) continue
      while (occupied.has(next)) next++
      slots.set(key, next++)
    }
    return rows.map(row => ({ ...row, slot: slots.get(id(row.uid)) })).sort((a, b) => a.slot - b.slot)
  }
}
