// node --test tools/cloudflare/test.mjs
import assert from 'node:assert/strict'
import { mkdir, mkdtemp, readFile, stat, truncate, writeFile } from 'node:fs/promises'
import { DatabaseSync } from 'node:sqlite'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { pathToFileURL } from 'node:url'
import { ASSET_LIMIT, build } from './build.mjs'
import { stale, workerFor } from './deploy.mjs'
import { Leaderboard, leaderboard } from './leaderboard.mjs'

const commit = 'a'.repeat(40)
const engine = 'kilowatt_tycoon-0123_bg.wasm'

async function release() {
  const root = await mkdtemp(join(tmpdir(), 'kwt-cloudflare-'))
  const game = join(root, 'target/kwt-game-web')
  await mkdir(join(game, 'full'), { recursive: true })
  await writeFile(join(game, 'index.html'), `${engine}<section id="game-launch" hidden>`)
  await writeFile(join(game, engine), '')
  await truncate(join(game, engine), ASSET_LIMIT + 1)
  await writeFile(join(game, 'full/edge.glb'), '')
  await truncate(join(game, 'full/edge.glb'), ASSET_LIMIT)
  for (const name of ['kwt-game-web.tar.gz', 'kwt-host.tar.gz', 'kwt-web-release.json']) {
    await writeFile(join(root, 'target', name), name)
  }
  const out = join(root, 'out')
  await build(join(root, 'target'), commit, out)
  return out
}

/** Just enough of an R2 bucket to see what the Worker asks for. */
function bucket(objects) {
  const meta = key => ({ size: objects[key].length, httpEtag: '"tag"' })
  return {
    async head(key) { return key in objects ? meta(key) : null },
    async get(key, { onlyIf, range }) {
      if (!(key in objects)) return null
      if (onlyIf.get('if-none-match') === '"tag"') return meta(key)
      const [, from, to] = /^bytes=(\d+)-(\d*)$/.exec(range?.get('range') ?? '') ?? []
      if (from === undefined) return { ...meta(key), body: objects[key] }
      const offset = Number(from)
      if (offset >= objects[key].length) throw new Error('range')
      const body = objects[key].slice(offset, to ? Number(to) + 1 : undefined)
      return { ...meta(key), body, range: { offset, length: body.length } }
    },
  }
}

test('large files and downloads come from R2, and everything else is an asset', async () => {
  const out = await release()
  assert.equal((await stat(join(out, 'site/full/edge.glb'))).size, ASSET_LIMIT)
  await assert.rejects(stat(join(out, 'site', engine)))
  assert.match(await readFile(join(out, 'site/index.html'), 'utf8'), /"game-launch" data-leaderboard="\/api\/leaderboard" hidden/)
  assert.equal((await stat(join(out, 'bucket/game', engine))).size, ASSET_LIMIT + 1)
  const latest = JSON.parse(await readFile(join(out, 'site/artifacts/latest.json')))
  assert.equal(latest.commit, commit)
  assert.equal(latest.files.length, 5)
  await assert.rejects(build(join(out, '../target'), commit, out), /not empty/)
  await assert.rejects(build(join(out, '../target'), 'v2', out), /full commit/)

  const { default: worker } = await import(pathToFileURL(join(out, 'worker.mjs')))
  const old = 'b'.repeat(40)
  const BUILDS = bucket({
    [`builds/${commit}/game/${engine}`]: 'engine',
    [`builds/${commit}/kwt-host.tar.gz`]: 'new host',
    [`builds/${old}/kwt-host.tar.gz`]: 'old host',
  })
  const ask = (path, headers = {}, method = 'GET') =>
    worker.fetch(new Request(`https://v2.example/${path}`, { method, headers }), { BUILDS })

  let r = await ask(engine)
  assert.deepEqual([r.status, r.headers.get('content-type'), await r.text()], [200, 'application/wasm', 'engine'])
  assert.match(r.headers.get('cache-control'), /immutable/)

  r = await ask('artifacts/latest/kwt-host.tar.gz')
  assert.deepEqual([r.status, r.headers.get('location')], [302, `/artifacts/${commit}/kwt-host.tar.gz`])
  assert.equal(await (await ask(`artifacts/${old}/kwt-host.tar.gz`)).text(), 'old host')

  const file = `artifacts/${commit}/kwt-host.tar.gz`
  r = await ask(file, { range: 'bytes=4-' })
  assert.deepEqual([r.status, r.headers.get('content-range'), await r.text()], [206, 'bytes 4-7/8', 'host'])
  assert.equal((await ask(file, { range: 'bytes=99-' })).status, 416)
  assert.equal((await ask(file, { 'if-none-match': '"tag"' })).status, 304)
  r = await ask(file, {}, 'HEAD')
  assert.deepEqual([r.status, r.headers.get('content-length')], [200, '8'])
  assert.equal((await ask(file, {}, 'POST')).status, 405)

  for (const path of ['missing.meta', 'artifacts/latest/', `artifacts/${commit}/game/${engine}`,
    `artifacts/${commit}/..%2fkwt-host.tar.gz`, `artifacts/${commit}/none`, '%ff', 'constructor']) {
    assert.equal((await ask(path)).status, 404, path)
  }
})

test('the deploy finds exactly one Worker', () => {
  const hosts = ['a.example', 'b.example']
  const on = (hostname, service) => ({ hostname, service })
  assert.equal(workerFor([on('a.example', 'game'), on('c.example', 'x'), on('b.example', 'game')], hosts), 'game')
  assert.throws(() => workerFor([on('a.example', 'game')], hosts), /b\.example/)
  assert.throws(() => workerFor([on('a.example', 'game'), on('b.example', 'other')], hosts), /different Workers/)
})

test('cleanup keeps the newest builds and the live one', () => {
  const id = n => n.toString(16).padStart(40, '0')
  const objects = [1, 2, 3, 4].flatMap(n => [
    { Key: `builds/${id(n)}/a`, LastModified: `2026-12-0${n}T00:00:00Z` },
    { Key: `builds/${id(n)}/b`, LastModified: `2026-12-0${n}T00:01:00Z` },
  ])
  objects.push({ Key: 'builds/notes.txt', LastModified: '2020-01-01T00:00:00Z' })
  assert.deepEqual(stale(objects, id(4), 2), [id(2), id(1)])
  assert.deepEqual(stale(objects, id(1), 2), [id(3), id(2)])
  assert.deepEqual(stale(objects, id(4), 10), [])
})

test('the leaderboard keeps best scores and never lists player IDs', async () => {
  const db = new DatabaseSync(':memory:')
  const exec = (query, ...values) => {
    const rows = db.prepare(query).all(...values)
    return { toArray: () => rows.map(row => ({ ...row })) }
  }
  const board = new Leaderboard({ storage: { sql: { exec } } })
  let allowed = true
  const env = {
    LEADERBOARD: { idFromName: name => name, get: () => board },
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

  // Lower scores change nothing, higher ones replace it, and neither renames.
  assert.equal((await (await post({ player_id: me.id, player_name: 'x', score: 400 })).json()).score, 500)
  assert.deepEqual(await (await post({ player_id: me.id, player_name: 'x', score: 900 })).json(), { ...me, score: 900 })

  // An ID this board never issued, such as one from an older save, starts over.
  const other = await (await post({ player_id: 'unknown', player_name: '', score: -20 })).json()
  assert.notEqual(other.id, 'unknown')
  assert.deepEqual(await list(), [{ player_name: 'Joule Thief', score: 900 }, { player_name: 'Player', score: -20 }])
  assert.equal((await list('?limit=1')).length, 1)
  assert.equal((await list('?limit=-1')).length, 1)
  assert.equal((await list('?limit=x')).length, 2)
  assert.equal([...(await (await post({ player_name: '🦆'.repeat(99), score: 1 })).json()).player_name].length, 32)

  for (const score of ['9', 1.5, null, 1e300]) assert.equal((await post({ player_name: 'x', score })).status, 400)
  assert.equal((await post(null)).status, 400)
  assert.equal((await post({ player_name: 'x'.repeat(2000), score: 1 })).status, 413)
  assert.equal((await post({ score: 1 }, { 'content-type': 'text/plain' })).status, 415)
  assert.equal((await leaderboard(new Request(url, { method: 'DELETE' }), env)).status, 405)
  allowed = false
  assert.equal((await post({ player_name: 'x', score: 1 })).status, 429)
  assert.equal((await list()).length, 3)
})
