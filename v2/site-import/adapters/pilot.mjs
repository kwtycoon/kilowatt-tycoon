// Read a site from the live network host in examples/connected/online.mjs.
// Its Sessions route covers the whole network. Limit this to small ones.
const base = process.env.KWT_OCPI_URL ?? 'http://127.0.0.1:8766/ocpi/2.3.0/'
const token = process.env.KWT_OCPI_TOKEN
const owner = { country_code: 'US', party_id: 'KWT' }
export const sites = [
  { ...owner, id: 'SIM-LOC-site-1', name: 'Quick Charge Express', layout: 'quick-charge',
    bays: ['SIM-1-1', 'SIM-1-2'], pads: [[2, 1], [4, 1]], hero: 'Ant' },
  { ...owner, id: 'SIM-LOC-site-2', name: 'First Street Station', layout: 'first-street' },
]
export const label = 'Live network'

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
  return { location, sessions }
}
