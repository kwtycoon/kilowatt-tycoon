import { pointer, record, SiteError, VERSION } from './contract.js'
import { checkLocation, checkSite } from './schema.generated.js'
import { autoLayout, layouts, placement, project, publicSite } from './projection.js'
export { SiteError, VERSION }

function validateShape(input) {
  const wrapped = 'location' in record(input)
  const check = wrapped ? checkSite : checkLocation
  if (check(input)) return
  const { instancePath, keyword, params } = check.errors[0]
  const child = params.missingProperty ?? params.additionalProperty
  const field = child ? pointer(instancePath, child) : instancePath
  const code = field === '/traffic' ? 'INVALID_TRAFFIC'
    : field === '/layout' ? 'INVALID_LAYOUT'
    : field.startsWith('/pads') ? 'INVALID_PADS'
    : field.startsWith('/faults/') ? 'INVALID_FAULT'
    : field.endsWith('/connectors') ? 'NO_CONNECTORS'
    : field.endsWith('/source') ? 'INVALID_SOURCE'
    : field.endsWith('/status') ? 'INVALID_STATUS'
    : params.type === 'number' || ['minimum', 'maximum', 'exclusiveMinimum'].includes(keyword) ?
      'INVALID_NUMBER' : 'INVALID_SNAPSHOT'
  throw new SiteError(code, field, 'Invalid snapshot field ' + field)
}

// Emit the small seed the normal game consumes. Keep import diagnostics
// separate so the game never needs protocol, account or session IDs.
export function opening(input, now = Date.now()) {
  const data = 'location' in record(input) ? input : { location: input }
  if (input.contract_version !== undefined && input.contract_version !== VERSION) {
    throw new SiteError('UNSUPPORTED_VERSION', '/contract_version')
  }
  validateShape(input)
  const location = record(data.location, '/location')
  const { id, name = id, country_code, party_id } = location
  const warnings = []
  let rows = project({ id, country_code, party_id }, data, now, warnings)
  const site = publicSite({
    id, name, layout: data.layout === undefined ? autoLayout(location, rows, warnings) : data.layout,
    hero: data.hero, pads: data.pads, transformer_kva: data.transformer_kva, traffic: data.traffic,
  })
  const layout = layouts.find(entry => entry.id === site.layout)
  if (!layout.adaptive && rows.length > layout.sample) {
    throw new SiteError('LAYOUT_CAPACITY', '/layout', layout.name + ' has only ' + layout.sample + ' charging positions')
  }
  if (!site.pads.length && !data.layout) rows = placement({})(rows)
  return {
    ...site, warnings,
    details: rows.map(({ base, connectors, session, occupied, measurement, fault }) => ({
      base, connectors, has_session: session !== null, occupied, measurement, fault,
    })),
    rows: rows.map(({ uid, status, capacity, dc, leads, head, lead_kw, kw, kwh, soc, limit_kw, fault,
                     vehicle_type, capacity_kwh, target_soc }, i) => ({
      slot: i + 1, uid, status, fault: fault?.type ?? null, capacity, dc, leads, head, lead_kw, kw, kwh, soc, limit_kw,
      vehicle_type, capacity_kwh, target_soc,
    })),
  }
}

// Preflight uses exactly the same projection as the game. Send the original
// snapshot after validation. Only the running engine can confirm placement.
export function validateSnapshot(input, now = Date.now()) {
  const { rows, layout, warnings } = opening(input, now)
  return { layout, cabinets: rows.length, warnings }
}

const plugs = { IEC_62196_T1: 'J1772', IEC_62196_T1_COMBO: 'CCS1', SAE_J3400: 'NACS', MCS: 'MCS' }

export function importReport(seed, installed) {
  if (!Array.isArray(installed)) throw new SiteError('START_FAILED')
  const bySlot = new Map(installed.map(item => [item.slot, item]))
  const warnings = [...seed.warnings]
  const positions = seed.rows.map((row, i) => {
    const { base, connectors, has_session, occupied, measurement, fault } = seed.details[i]
    const placed = bySlot.get(row.slot)
    const pad = seed.pads[i]
    if (!placed || (pad && String(pad) !== String(placed.pad))) {
      throw new SiteError('PLACEMENT_FAILED', pad ? '/pads/' + i : base)
    }
    const { vehicle, leads, engaged, fault_head } = placed
    if (placed.fault !== row.fault) throw new SiteError('FAULT_FAILED', base + '/status')
    if (occupied !== (vehicle != null) || occupied !== (engaged != null)) {
      throw new SiteError('OCCUPANCY_FAILED', base + '/status')
    }
    if (occupied && vehicle !== row.vehicle_type) {
      warnings.push({ code: row.vehicle_type ? 'VEHICLE_SUBSTITUTED' : 'VEHICLE_ASSUMED', field: base })
    }
    const expected = row.leads.map(lead => plugs[lead])
    const selected = engaged ?? fault_head
    if (expected.some((plug, j) => !plug || !leads.includes(plug) ||
        (row.head === j && selected != null && leads[selected] !== plug)) ||
        expected.length !== leads.length || leads.some(lead => !expected.includes(lead))) {
      warnings.push({ code: 'CONNECTOR_APPROXIMATION', field: base + '/connectors' })
    }
    return {
      slot: row.slot, pad: placed.pad, uid: row.uid, status: row.status, occupied,
      restored_session: occupied && has_session, vehicle_type: vehicle,
      connectors, connector_id: occupied ? connectors[row.head]?.id ?? null : null,
      fault: fault && { ...fault, game_lead: ['A', 'B'][fault_head] ?? null },
      game_leads: leads, game_connector: leads[engaged] ?? null,
      capacity_w: row.capacity, limit_kw: row.limit_kw, instantaneous_kw: row.kw, measurement,
    }
  })
  if (bySlot.size !== positions.length || installed.length !== positions.length) {
    throw new SiteError('PLACEMENT_FAILED', '/location/evses')
  }
  return {
    layout: seed.layout, cabinets: positions.length,
    faulted_cabinets: positions.filter(p => p.fault).length,
    occupied_bays: positions.filter(p => p.occupied).length,
    restored_sessions: positions.filter(p => p.restored_session).length,
    positions, warnings,
  }
}

// Each new document owns one request. Remove the listener before parsing
// the snapshot. Later messages cannot replace a running company.
function receive(from, request_id, send) {
  return new Promise((resolve, reject) => {
    function finish() {
      clearTimeout(timer)
      window.removeEventListener('message', read)
    }
    function read(event) {
      const data = event.data
      if (event.source !== window.parent || event.origin !== from || data?.type !== 'kwt:open') return
      if (data.request_id !== request_id) return
      finish()
      if (data.contract_version !== VERSION) reject(new SiteError('UNSUPPORTED_VERSION', '/contract_version'))
      else if (data.site == null) reject(new SiteError('SOURCE_UNAVAILABLE'))
      else resolve(data.site)
    }
    const timer = setTimeout(() => {
      finish()
      reject(new SiteError('SOURCE_TIMEOUT'))
    }, 30_000)
    window.addEventListener('message', read)
    send('kwt:ready')
  })
}

export async function beginOpening(hash) {
  const args = new URLSearchParams(hash.slice(1))
  const from = args.get('embed')
  if (from !== null && (window.parent === window || from === 'null' || new URL(from).origin !== from)) {
    throw new SiteError('INVALID_PARENT')
  }
  const request_id = crypto.randomUUID()
  let done = false
  function send(type, fields) {
    if (done || !from) return
    window.parent.postMessage({ type, contract_version: VERSION, request_id, ...fields }, from)
    if (type === 'kwt:started' || type === 'kwt:error') done = true
  }
  function fail(error, fallback = 'START_FAILED') {
    const { code, field } = error instanceof SiteError ? error : new SiteError(fallback)
    send('kwt:error', { code, field })
  }
  try {
    if (!from && hash.length > 128 * 1024) throw new SiteError('LINK_TOO_LARGE')
    const input = from ? await receive(from, request_id, send) : JSON.parse(args.get('site'))
    const seed = opening(input)
    send('kwt:accepted', { layout: seed.layout, cabinets: seed.rows.length })
    return {
      seed, fail,
      started(installed) { send('kwt:started', importReport(seed, installed)) },
    }
  } catch (error) {
    fail(error, 'INVALID_SNAPSHOT')
    throw error
  }
}

export async function readOpening(hash) {
  return (await beginOpening(hash)).seed
}
