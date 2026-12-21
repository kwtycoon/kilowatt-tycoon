// node --test tools/cloudflare/test.mjs
import assert from 'node:assert/strict'
import { execFile, execFileSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile, readdir, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { DatabaseSync } from 'node:sqlite'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { gzipSync } from 'node:zlib'
import { Leaderboard, leaderboard } from './leaderboard.mjs'
import worker from './worker.mjs'

const engine = 'kilowatt_tycoon-0123456789abcdef_bg.wasm'

test('all public entry points redirect to one HTTPS origin before assets or scores', async () => {
  for (const origin of ['http://kwtycoon.com', 'http://www.kwtycoon.com', 'https://www.kwtycoon.com']) {
    for (const path of ['/', '/version.txt', '/?view=2d&network=a%2Fb', '//other.example/x', '/api/leaderboard']) {
      const request = new Request(origin + path, { method: path === '/api/leaderboard' ? 'POST' : 'GET' })
      const response = await worker.fetch(request, {})
      assert.equal(response.status, 308)
      assert.equal(response.headers.get('location'), 'https://kwtycoon.com' + path)
    }
  }
  for (const origin of ['https://kwtycoon.com', 'http://127.0.0.1:8080']) {
    const request = new Request(origin + '/version.txt')
    const asset = new Response('tested version')
    const env = { ASSETS: { fetch: incoming => {
      assert.equal(incoming, request)
      return asset
    } } }
    assert.equal(await worker.fetch(request, env), asset)
  }
})

test('deployment retries partial responses but still rejects bad files and accepted invalid scores', async t => {
  const root = await mkdtemp(join(tmpdir(), 'kwt-address-'))
  t.after(() => rm(root, { recursive: true, force: true }))
  await mkdir(join(root, 'site'))
  await mkdir(join(root, 'large'))
  const packed = gzipSync('engine')
  await writeFile(join(root, 'site/version.txt'), 'abc123\n')
  await writeFile(join(root, 'site/index.html'), 'page')
  await writeFile(join(root, 'site', engine + '.gz'), packed)
  await writeFile(join(root, 'large', engine), 'engine')

  let pages = 0, downloads = 0, posts = 0, acceptInvalid = false
  const server = createServer((req, res) => {
    if (req.url === '/version.txt') return res.end('abc123\n')
    if (req.url === '/') return res.end(++pages === 1 ? 'previous page' : 'page')
    if (req.url === '/' + engine + '.gz') {
      if (++downloads === 1) {
        res.writeHead(200, { 'Content-Length': packed.length, Connection: 'close' })
        return res.end(packed.subarray(0, 5))
      }
      return res.end(packed)
    }
    if (req.url === '/' + engine) return res.writeHead(200, { 'Content-Encoding': 'gzip' }).end(packed)
    if (req.url === '/api/leaderboard') {
      if (req.method === 'GET') return res.end('[]')
      posts++
      if (posts === 1) return res.writeHead(503).end()
      return res.writeHead(acceptInvalid ? 201 : 400).end()
    }
    res.writeHead(404).end()
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  t.after(() => server.close())
  const address = 'http://127.0.0.1:' + server.address().port
  const script = fileURLToPath(new URL('check.sh', import.meta.url))
  // Keep the real curl, cmp and jq checks. Skip only the retry delays.
  const check = () => promisify(execFile)('bash', [
    '-c', 'sleep() { :; }; source "$@"', 'check', script, root, address,
  ], { env: { ...process.env, GITHUB_ACTIONS: 'true' } })
  assert.match((await check()).stdout, /serves abc123 with its leaderboard/)
  assert.equal(pages, 2)
  assert.equal(downloads, 2)
  assert.equal(posts, 2)
  acceptInvalid = true
  await assert.rejects(check(), { stderr: /invalid score accepted \(HTTP 201\)/ })
  assert.equal(posts, 3)
  await writeFile(join(root, 'large', engine), 'different engine')
  await assert.rejects(check(), error =>
    error.stderr.includes('::error::' + address + ' failed unpacked engine for abc123'))
  assert.equal(posts, 3)
})

test('staging keeps every file within the limit and turns the leaderboard on', async () => {
  const target = await mkdtemp(join(tmpdir(), 'kwt-cloudflare-'))
  const big = Buffer.alloc(26 * 1024 * 1024)
  const files = {
    'index.html': '<section id="game-launch" hidden>', [engine]: big, [`${engine}.gz`]: 'packed engine',
    'v2/art/a.glb': 'usual', 'v2/art/a.glb.gz': 'packed usual', 'full/v2/art/a.glb': big, 'full/v2/art/a.glb.gz': big,
    'full/v2/art/b.glb': big, 'full/v2/art/b.glb.gz': 'packed full',
  }
  for (const [name, content] of Object.entries(files)) {
    await mkdir(dirname(join(target, 'game', name)), { recursive: true })
    await writeFile(join(target, 'game', name), content)
  }
  execFileSync('tar', ['-czf', join(target, 'kwt-game-web.tar.gz'), '-C', join(target, 'game'), '.'])
  execFileSync('bash', [fileURLToPath(new URL('stage.sh', import.meta.url)), target, 'abc123'])
  const read = name => readFile(join(target, 'cloudflare/site', name), 'utf8')
  const site = await readdir(join(target, 'cloudflare/site'), { recursive: true })
  for (const name of [engine, 'full/v2/art/a.glb', 'full/v2/art/b.glb']) assert.ok(!site.includes(name), name)
  assert.equal(await read('full/v2/art/a.glb.gz'), 'packed usual')
  assert.equal(await read('full/v2/art/b.glb.gz'), 'packed full')
  assert.equal(await read('index.html'), '<section id="game-launch" data-leaderboard="/api/leaderboard" hidden>')
  assert.equal(await read('version.txt'), 'abc123\n')
})

test('the Worker serves a large file from its compressed copy', async () => {
  const env = { ASSETS: { fetch: async url => new URL(url.url ?? url).pathname === `/${engine}.gz`
    ? new Response('packed', { headers: { 'Cache-Control': 'immutable' } }) : new Response(null, { status: 404 }) } }
  const ask = (path, init) => worker.fetch(new Request(`https://v2.example${path}`, init), env)
  const r = await ask(`/${engine}`)
  assert.deepEqual([r.status, ...['content-type', 'content-encoding', 'cache-control'].map(name => r.headers.get(name))],
    [200, 'application/wasm', 'gzip', 'immutable'])
  for (const path of ['/missing.glb', '/missing.meta', `/${engine}.meta`, '/api/other']) {
    assert.equal((await ask(path)).status, 404, path)
  }
  assert.equal((await ask('/', { method: 'POST' })).status, 405)
})

test('the leaderboard keeps one best score per player and never lists IDs', async () => {
  const db = new DatabaseSync(':memory:')
  const exec = (query, ...values) => {
    const rows = db.prepare(query).all(...values)
    return { toArray: () => rows.map(row => ({ ...row })) }
  }
  const board = new Leaderboard({ storage: { sql: { exec } } })
  let allowed = true
  const env = {
    LEADERBOARD: { getByName: () => ({ fetch: (...request) => board.fetch(new Request(...request)) }) },
    SUBMISSIONS: { limit: async () => ({ success: allowed }) },
  }
  const url = 'https://v2.example/api/leaderboard'
  const post = (body, headers = {}) => {
    const text = JSON.stringify(body)
    return leaderboard(new Request(url, { method: 'POST', body: text,
      headers: { 'content-type': 'application/json', 'content-length': String(text.length), ...headers } }), env)
  }
  const list = async (query = '') => (await leaderboard(new Request(url + query), env)).json()

  assert.deepEqual(await list(), [])
  const first = await post({ player_id: null, player_name: ' Joule\n\u202eThief ', score: 500 })
  const me = await first.json()
  assert.deepEqual([first.status, me.player_name, me.score], [201, 'Joule Thief', 500])

  // A lower score changes nothing. A better one brings the name it was earned under.
  assert.deepEqual(await (await post({ player_id: me.id, player_name: 'New company', score: 400 })).json(), me)
  assert.deepEqual(await (await post({ player_id: me.id, player_name: 'Watt', score: 900 })).json(),
    { id: me.id, player_name: 'Watt', score: 900 })

  // An ID this board never issued, such as one from an older save, starts over.
  const other = await (await post({ player_id: 'unknown', player_name: '', score: -20 })).json()
  assert.notEqual(other.id, 'unknown')
  assert.deepEqual(await list(), [{ player_name: 'Watt', score: 900 }, { player_name: 'Player', score: -20 }])

  // Whoever reached a score first stays ahead, even after posting it again.
  await post({ player_name: 'Later', score: 900 })
  await post({ player_id: me.id, player_name: 'Watt', score: 900 })
  assert.deepEqual((await list('?limit=2')).map(row => row.player_name), ['Watt', 'Later'])
  assert.equal((await list('?limit=-1')).length, 1)
  assert.equal((await list('?limit=x')).length, 3)
  assert.equal([...(await (await post({ player_name: '🦆'.repeat(99), score: 1 })).json()).player_name].length, 20)

  for (const score of ['9', 1.5, null, 1e15, -1e15]) assert.equal((await post({ player_name: 'x', score })).status, 400)
  assert.equal((await post(null)).status, 400)
  assert.equal((await post({ player_name: 'x'.repeat(2000), score: 1 })).status, 413)
  assert.equal((await post({ score: 1 }, { 'content-type': 'text/plain' })).status, 415)
  assert.equal((await leaderboard(new Request(url, { method: 'DELETE' }), env)).status, 405)
  allowed = false
  assert.equal((await post({ player_name: 'x', score: 1 })).status, 429)
  assert.equal((await list()).length, 4)
  env.LEADERBOARD = { getByName: () => ({ fetch: async () => { throw new Error('over the daily limit') } }) }
  const busy = await leaderboard(new Request(url), env)
  assert.deepEqual([busy.status, await busy.json()], [503, { error: 'The leaderboard is busy, try again later' }])
})
