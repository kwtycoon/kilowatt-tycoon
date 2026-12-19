// Loopback example. Any local user can join as a new player. A deployment
// must replace this policy with its own sign-in and site permissions.
import { createReadStream, readFileSync, realpathSync } from 'node:fs'
import { realpath, stat } from 'node:fs/promises'
import { once } from 'node:events'
import { createServer } from 'node:http'
import { extname, join, sep } from 'node:path'
import { pathToFileURL } from 'node:url'
import { isDeepStrictEqual } from 'node:util'

const types = {
  '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm',
  '.json': 'application/json', '.png': 'image/png', '.jpg': 'image/jpeg',
  '.svg': 'image/svg+xml', '.webp': 'image/webp', '.woff2': 'font/woff2',
}

async function readBody(req) {
  const chunks = []
  let length = 0
  for await (const chunk of req) {
    length += chunk.length
    if (length > 64 * 1024) throw new Error('Request too large')
    chunks.push(chunk)
  }
  return JSON.parse(Buffer.concat(chunks).toString())
}

// Supplying a host leaves its clock, connections and lifetime with the caller.
export async function serve(directory, { port = 0, host: attached } = {}) {
  const root = realpathSync(directory)
  const page = readFileSync(join(root, 'index.html'), 'utf8')
  if (!page.includes('kilowatt_tycoon-') || !page.includes('TrunkApplicationStarted')) {
    throw new Error('Pass the unpacked public game directory')
  }
  const html = page.replace('<head>', '<head><script src="/connect.js" defer></script>')
  const script = readFileSync(new URL('./connect.js', import.meta.url))
  // An application may own the simulation in another process. Load the
  // local Wasm runtime only when this server owns the demo.
  if (attached !== undefined && ['join', 'poll', 'leave', 'compatibility'].some(key =>
    typeof attached?.[key] !== 'function')) throw new TypeError('Expected a player host')
  const host = attached ?? (await import('./wasm-host.mjs')).Host.demo(Date.now())
  const expected = await host.compatibility()
  const fields = ['game', 'interface', 'tick_hz', 'layout_revisions']
  if (fields.some(key => expected?.[key] == null)) throw new Error('Missing game compatibility information')
  const server = createServer(async (req, res) => {
    const address = '127.0.0.1:' + server.address().port
    const origin = 'http://' + address
    res.setHeader('X-Content-Type-Options', 'nosniff')
    res.setHeader('Cache-Control', 'no-store')
    if (req.headers.host !== address) return res.writeHead(403).end()
    try {
      const { pathname } = new URL(req.url, origin)
      if (req.method === 'POST') {
        if (req.headers.origin !== origin || req.headers['content-type'] !== 'application/json') {
          return res.writeHead(403).end()
        }
        const data = await readBody(req)
        const now = Date.now()
        const token = req.headers['x-tab']
        let result
        if (pathname === '/join') {
          // Compare the game that actually loaded, before allocating a tab.
          // This local demo uses exact pairs, including prerelease versions.
          for (const key of fields) {
            if (!isDeepStrictEqual(data?.[key], expected[key])) {
              return res.writeHead(409, { 'Content-Type': 'text/plain' }).end(
                'Incompatible ' + key + '. Load the game and host together from release ' + expected.game + '.')
            }
          }
          const id = await host.join(now)
          try {
            result = { ...await host.poll(id, now, {}), token: id }
          } catch (error) {
            await host.leave(id)
            throw error
          }
        } else if (!token) {
          return res.writeHead(400).end()
        } else if (pathname === '/poll') {
          result = await host.poll(token, now, data)
        } else if (pathname === '/leave') {
          await host.leave(token)
          return res.writeHead(204).end()
        } else {
          return res.writeHead(404).end()
        }
        return res.writeHead(200, { 'Content-Type': 'application/json' }).end(JSON.stringify(result))
      }
      if (req.method !== 'GET') return res.writeHead(405).end()
      if (pathname === '/') return res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(html)
      if (pathname === '/connect.js') return res.writeHead(200, { 'Content-Type': types['.js'] }).end(script)
      // No directory listings or fallback to the checkout, host or parent.
      if (!/^\/(assets\/|full\/|v2\/|kilowatt_tycoon-[\w.-]+$|splash-[\w.-]+\.css$)/.test(pathname)) {
        return res.writeHead(404).end()
      }
      const file = await realpath(join(root, decodeURIComponent(pathname)))
      if (!file.startsWith(root + sep) || !(await stat(file)).isFile()) return res.writeHead(404).end()
      res.setHeader('Content-Type', types[extname(file)] ?? 'application/octet-stream')
      createReadStream(file).on('error', () => res.destroy()).pipe(res)
    } catch {
      res.writeHead(req.method === 'POST' ? 400 : 404).end()
    }
  })
  try {
    server.listen(port, '127.0.0.1')
    await once(server, 'listening')
  } catch (error) {
    if (!attached) host.company.free()
    throw error
  }
  if (!attached) {
    const timer = setInterval(() => host.wake(Date.now()), 100)
    server.on('close', () => {
      clearInterval(timer)
      host.company.free()
    })
  }
  return server
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const server = await serve(process.argv[2] ?? 'target/kwt-game-web', { port: Number(process.argv[3] ?? 0) })
  console.log('Open two tabs at http://127.0.0.1:' + server.address().port + '/?network')
}
