// Static assets answer first. This only sees what they cannot hold: files
// over the asset size limit, downloads, scores, and missing paths.
import { leaderboard } from './leaderboard.mjs'
import { commit, large, types } from './release.mjs'

export { Leaderboard } from './leaderboard.mjs'

const immutable = 'public, max-age=31536000, immutable'

export function locate(pathname) {
  let path
  try {
    path = decodeURIComponent(pathname).slice(1)
  } catch {
    return
  }
  if (Object.hasOwn(large, path)) {
    const cache = path.startsWith('kilowatt_tycoon-') ? immutable : 'public, max-age=0, must-revalidate'
    return { key: `builds/${commit}/game/${path}`, type: large[path], cache }
  }
  const [, build, file] = /^artifacts\/(latest|[0-9a-f]{40})\/([\w-][\w.-]*)$/.exec(path) ?? []
  if (build === 'latest') return { redirect: `/artifacts/${commit}/${file}` }
  if (build) {
    const type = types[file.slice(file.lastIndexOf('.'))] ?? 'application/octet-stream'
    return { key: `builds/${build}/${file}`, type, cache: immutable }
  }
}

function plain(status, headers) {
  return new Response(null, { status, headers })
}

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url)
    if (pathname === '/api/leaderboard') return leaderboard(request, env)
    const found = locate(pathname)
    if (!found) return new Response('Not found\n', { status: 404 })
    if (request.method !== 'GET' && request.method !== 'HEAD') return plain(405, { Allow: 'GET, HEAD' })
    if (found.redirect) return plain(302, { Location: found.redirect, 'Cache-Control': 'no-store' })

    const ranged = request.method === 'GET' && request.headers.has('range')
    let object
    try {
      object = request.method === 'HEAD'
        ? await env.BUILDS.head(found.key)
        : await env.BUILDS.get(found.key, { onlyIf: request.headers, ...(ranged && { range: request.headers }) })
    } catch (error) {
      // R2 rejects a range outside the file. Anything else is our failure.
      if (ranged) return plain(416)
      throw error
    }
    if (!object) return new Response('Not found\n', { status: 404 })
    const headers = new Headers({
      'Content-Type': found.type,
      'Cache-Control': found.cache,
      'Accept-Ranges': 'bytes',
      'X-Content-Type-Options': 'nosniff',
      ETag: object.httpEtag,
    })
    if (request.method === 'HEAD') {
      headers.set('Content-Length', object.size)
      return plain(200, headers)
    }
    // A conditional request that did not match returns metadata alone.
    if (!object.body) return plain(request.headers.has('if-match') ? 412 : 304, headers)
    if (ranged && object.range) {
      const { offset = 0, length = object.size - offset } = object.range
      headers.set('Content-Range', `bytes ${offset}-${offset + length - 1}/${object.size}`)
      headers.set('Content-Length', length)
      return new Response(object.body, { status: 206, headers })
    }
    headers.set('Content-Length', object.size)
    return new Response(object.body, { headers })
  },
}
