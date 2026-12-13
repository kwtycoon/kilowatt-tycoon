// Optional read-only API adapter. Sources, credentials and upstream URLs
// stay in this process. Only the location list gets to read local routes.
import { createServer } from 'node:http'
import { readdir, readFile } from 'node:fs/promises'
import { extname, join } from 'node:path'
import { autoLayout, placement, project, publicSite } from '../../../assets/js/site/projection.js'

const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css' }

// Return the same small input an extension can post. Strip driver, contract,
// payment and telemetry fields outside the game's supported subset.
function snapshot(site, data, place) {
  const rows = place(project(site, data))
  const keys = { country_code: site.country_code, party_id: site.party_id }
  const { id, name, layout, hero, transformer_kva, pads, traffic } = publicSite({
    ...site, layout: site.layout ?? autoLayout(data.location, rows),
  })
  const limits_kw = Object.fromEntries(rows.filter(row => row.limit_kw !== null).map(row => [row.uid, row.limit_kw]))
  const statuses = new Map(data.location.evses.map(unit => [unit.uid, unit.status.toUpperCase()]))
  const evses = [], sessions = [], measurements = {}, vehicles = {}, positions = [], faults = Object.create(null)
  for (const row of rows) {
    const { uid, head, session, kwh, soc, updated, vehicle_type, capacity_kwh, target_soc,
      connectors, measurement, fault } = row
    // Keep status conflicts visible to the receiving game's own report.
    evses.push({ uid, status: statuses.get(uid), connectors })
    if (fault?.source === 'supplied') faults[uid] = { type: fault.type, connector_id: fault.connector_id ?? undefined }
    if (pads[row.slot - 1]) positions.push(pads[row.slot - 1])
    if (!session) continue
    const key = 'session-' + row.slot
    sessions.push({ ...keys, id: key, status: 'ACTIVE', location_id: id, evse_uid: uid,
      connector_id: head === null ? undefined : connectors[head].id, kwh,
      charging_periods: soc === null ? [] : [{
        start_date_time: updated ?? new Date().toISOString(),
        dimensions: [{ type: 'STATE_OF_CHARGE', volume: soc }],
      }] })
    // This adapter redacts the original session start. A pre-session
    // sample must never become fresh just because the start was stripped.
    if (measurement && (row.kw !== null || measurement.source !== 'instantaneous')) measurements[key] = measurement
    vehicles[key] = { type: vehicle_type, capacity_kwh, target_soc }
  }
  return { contract_version: 1, layout, hero, transformer_kva, limits_kw, pads: positions, traffic,
    location: { ...keys, id, name, evses }, sessions, measurements, vehicles, faults }
}

export async function serve(root, source, port, gameURL) {
  const sites = new Map(source?.sites.map(site => [site.id, site]))
  const directory = source?.sites.map(publicSite)
  if (source && (sites.size !== source.sites.length || !sites.size)) throw Error('Expected unique site IDs')
  const places = new Map(Array.from(sites.values(), site => [site, placement(site)]))
  const interval = source?.interval ?? 5_000
  if (!Number.isSafeInteger(interval) || interval < 1_000) throw Error('Invalid poll interval')
  const files = new Set((await readdir(root, { recursive: true })).filter(file =>
    file === 'index.html' || /^assets\/[\w-]+\.(css|js)$/.test(file)))
  const game = new URL(gameURL).origin
  const server = createServer(async (req, res) => {
    const origin = 'http://127.0.0.1:' + server.address().port
    res.setHeader('Cache-Control', 'no-store')
    res.setHeader('X-Content-Type-Options', 'nosniff')
    res.setHeader('Referrer-Policy', 'no-referrer')
    res.setHeader('Content-Security-Policy',
      "default-src 'self'; img-src " + game + "; frame-src " + game + "; frame-ancestors 'none'; base-uri 'none'")
    const send = (status, data) => {
      res.writeHead(status, { 'Content-Type': 'application/json' })
      res.end(JSON.stringify(data))
    }
    if (req.method !== 'GET') return send(405)
    if ('http://' + req.headers.host !== origin ||
        (req.headers.origin && req.headers.origin !== origin)) return send(403)
    try {
      const url = new URL(req.url, origin)
      if (source && (url.pathname === '/sites' || url.pathname === '/observe')) {
        if (req.headers['sec-fetch-site'] && req.headers['sec-fetch-site'] !== 'same-origin') return send(403)
        if (url.pathname === '/sites') return send(200, { sites: directory, label: source.label, interval })
        const site = sites.get(url.searchParams.get('site'))
        if (!site) return send(404)
        const data = await source.read(site, AbortSignal.timeout(10_000))
        return send(200, snapshot(site, data, places.get(site)))
      }
      const file = url.pathname === '/' ? 'index.html' : url.pathname.slice(1)
      if (!files.has(file)) return send(404)
      const bytes = await readFile(join(root, file))
      res.writeHead(200, { 'Content-Type': types[extname(file)] })
      res.end(bytes)
    } catch (error) {
      send([401, 403, 404].includes(error?.status) ? error.status : 502)
    }
  })
  return new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(port, '127.0.0.1', () => resolve(server))
  })
}
