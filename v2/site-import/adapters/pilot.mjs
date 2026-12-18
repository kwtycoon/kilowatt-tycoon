// The pre-provisioned two-site OCPI 2.3.0 Sender in tools/network.
// Its Sessions route is network-wide. Limit this example to the small pilot.
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'

const base = 'http://127.0.0.1:8765/ocpi/2.3.0/'
// The disposable --demo pilot generates a partner key and a separate
// read-only console key. A standalone OCPI token works without the console.
const directory = process.env.KWT_PILOT_DIR
const key = async name => (await readFile(join(directory, name + '.key'), 'utf8')).trim()
const token = directory ? await key('ocpi') : process.env.KWT_OCPI_TOKEN
const viewer = directory && await key('viewer')
const owner = { country_code: 'US', party_id: 'KWT' }
export const sites = [
  { ...owner, id: 'express', name: 'Quick Charge Express', layout: 'quick-charge',
    bays: ['DC-01', 'DC-02'], pads: [[2, 1], [4, 1]], hero: 'Ant' },
  { ...owner, id: 'first-street', name: 'First Street Station', layout: 'first-street',
    bays: ['AC-01', 'AC-02', 'AC-03'], pads: [[4, 5], [8, 9]] },
]
export const label = 'Network pilot'

async function get(path, signal) {
  if (!token) throw Error('Set KWT_OCPI_TOKEN')
  const response = await fetch(base + path, {
    signal, redirect: 'error',
    headers: { Authorization: 'Token ' + Buffer.from(token).toString('base64') },
  })
  if (!response.ok) throw response
  const result = await response.json()
  if (result.status_code !== 1000) throw Error('OCPI error')
  return { data: result.data, total: Number(response.headers.get('X-Total-Count') ?? NaN) }
}

// Only this pilot owns the station-attempt mapping (tools/network/roaming.py).
// The wire transaction UUID is independent of the OCPI session identifier.
export function pilotMeters(site, sessions, snapshot) {
  const meters = new Map()
  if (snapshot.protocol !== 'ocpp2.0.1' || snapshot.stale) return meters
  for (const session of sessions) {
    if (session.status !== 'ACTIVE' || session.location_id !== site.id) continue
    const station = session.evse_uid
    const transaction = snapshot.peers[station]?.transaction
    if (!transaction || !site.bays.includes(station)) continue
    const event = snapshot.feed.findLast(e =>
      e.source === 'ocpp' && e.direction === 'out' && e.action === 'TransactionEvent' &&
      e.station === station && e.transaction === transaction &&
      station + '-' + e.attempt === session.id)
    const wire = event?.payload?.[3]
    if (wire?.eventType !== 'Updated' || wire.transactionInfo?.transactionId !== transaction ||
        wire.evse?.id !== 1 || String(wire.evse.connectorId) !== session.connector_id) continue
    const meter = wire.meterValue?.at(-1)
    if (!meter) continue
    // The pilot samples the physical outlet in stations.py. The console
    // redacts some optional fields, including location, from its wire view.
    meters.set(session.id, {
      timestamp: meter.timestamp,
      sampledValue: meter.sampledValue.map(s => ({ location: 'Outlet', ...s })),
    })
  }
  return meters
}

export async function read(site, signal) {
  const { data: location } = await get('locations/' + encodeURIComponent(site.id), signal)
  const sessions = []
  let expected
  do {
    const { data, total } = await get('sessions?offset=' + sessions.length, signal)
    expected ??= total
    if (!Array.isArray(data) || !Number.isInteger(total) || total !== expected ||
        sessions.length + data.length > total || (!data.length && total > sessions.length)) {
      throw Error('Incomplete page')
    }
    sessions.push(...data)
  } while (sessions.length < expected)
  if (!viewer) return { location, sessions }
  const result = await fetch(new URL('/api/snapshot', base), {
    signal, redirect: 'error', headers: { Authorization: 'Bearer ' + viewer },
  })
  if (!result.ok) throw result
  return { location, sessions, meters: pilotMeters(site, sessions, await result.json()) }
}
