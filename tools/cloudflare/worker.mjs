// Redirect before serving files so all players use the same storage origin.
import { leaderboard } from './leaderboard.mjs'

export { Leaderboard } from './leaderboard.mjs'

const types = { wasm: 'application/wasm', glb: 'model/gltf-binary' }

export default {
  async fetch(request, env) {
    const url = new URL(request.url)
    if (url.hostname === 'www.kwtycoon.com' ||
        (url.hostname === 'kwtycoon.com' && url.protocol === 'http:')) {
      url.host = 'kwtycoon.com'
      url.protocol = 'https:'
      url.port = ''
      return Response.redirect(url.href, 308)
    }
    if (url.pathname === '/api/leaderboard') return leaderboard(request, env)
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return new Response(null, { status: 405, headers: { Allow: 'GET, HEAD' } })
    }
    const asset = await env.ASSETS.fetch(request)
    if (asset.status !== 404) return asset
    // The launcher asks for the .gz of a large file and unpacks it. If it
    // cannot, it asks for the plain file, which the browser unpacks instead.
    const type = types[url.pathname.split('.').pop()]
    const packed = type && await env.ASSETS.fetch(new URL(`${url.pathname}.gz`, url))
    if (!packed?.ok) return new Response('Not found\n', { status: 404, headers: { 'Cache-Control': 'no-store' } })
    const headers = new Headers(packed.headers)
    headers.set('Content-Type', type)
    headers.set('Content-Encoding', 'gzip')
    return new Response(packed.body, { encodeBody: 'manual', headers })
  },
}
