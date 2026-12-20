// Split a tested release pair into Worker assets and R2 objects. Run after
// `release.mjs pair`: node tools/cloudflare/build.mjs target COMMIT OUTPUT
import { createHash } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { copyFile, mkdir, readFile, readdir, stat, writeFile } from 'node:fs/promises'
import { dirname, extname, join } from 'node:path'
import { pathToFileURL } from 'node:url'

// Workers refuses a larger static asset.
export const ASSET_LIMIT = 25 * 1024 * 1024
export const BUCKET = 'kwt-v2-builds'

const types = {
  '.wasm': 'application/wasm', '.glb': 'model/gltf-binary', '.gz': 'application/gzip',
  '.json': 'application/json', '.md': 'text/markdown; charset=utf-8',
}

async function sha256(path) {
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(path)) hash.update(chunk)
  return hash.digest('hex')
}

async function place(from, to) {
  await mkdir(dirname(to), { recursive: true })
  await copyFile(from, to)
}

const size = bytes => bytes < 1e6 ? `${Math.ceil(bytes / 1e3)} kB` : `${(bytes / 1e6).toFixed(1)} MB`

function page(commit, files) {
  const about = {
    'kwt-game-web.tar.gz': 'The browser game, ready to serve from a web root',
    'kwt-host.tar.gz': '@kwt/host, the engine and OCPP/OCPI adapters for Node and Workers',
    'kwt-web-release.json': 'Versions and checksums for the matched pair',
    'README.md': 'How to run and embed this build',
    'SHA256SUMS': 'Checksums for sha256sum -c',
  }
  const source = `https://github.com/kwtycoon/kilowatt-tycoon/tree/${commit}`
  const rows = files.map(f => `<tr><td><a href="/artifacts/${commit}/${f.file}">${f.file}</a></td>` +
    `<td>${about[f.file]}</td><td>${size(f.bytes)}</td></tr>`).join('\n')
  return `<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Kilowatt Tycoon v2 builds</title>
<style>body{font:16px/1.5 system-ui,sans-serif;max-width:52rem;margin:2rem auto;padding:0 1rem;color-scheme:light dark}
td{padding:.4rem 1rem .4rem 0;vertical-align:top}td:last-child{white-space:nowrap}</style>
<h1>Kilowatt Tycoon v2 builds</h1>
<p>The game and host SDK from <a href="${source}">commit <code>${commit.slice(0, 7)}</code></a>,
the same build now running at <a href="/">this address</a>. GPL-3.0, with source at that commit.</p>
<table>${rows}</table>
<p>Use <code>/artifacts/latest/FILE</code> in scripts, or <a href="/artifacts/latest.json">latest.json</a> for the commit and checksums.</p>
</html>
`
}

export async function build(target, commit, out) {
  if (!/^[0-9a-f]{40}$/.test(commit)) throw new Error('Expected a full commit hash')
  const game = join(target, 'kwt-game-web')
  const site = join(out, 'site')
  const bucket = join(out, 'bucket')
  await mkdir(out, { recursive: true })
  if ((await readdir(out)).length) throw new Error(`${out} is not empty`)

  const large = {}
  for (const entry of await readdir(game, { recursive: true, withFileTypes: true })) {
    if (!entry.isFile()) continue
    const from = join(entry.parentPath, entry.name)
    const path = from.slice(game.length + 1)
    if ((await stat(from)).size > ASSET_LIMIT) {
      large[path] = types[extname(path)] ?? 'application/octet-stream'
      await place(from, join(bucket, 'game', path))
    } else {
      await place(from, join(site, path))
    }
  }

  // This site has a leaderboard. The downloads, which are this same build
  // on somebody else's server, do not.
  const index = join(site, 'index.html')
  const launch = '<section id="game-launch"'
  const parts = (await readFile(index, 'utf8')).split(launch)
  if (parts.length !== 2) throw new Error('index.html has no single launch section')
  await writeFile(index, parts.join(`${launch} data-leaderboard="/api/leaderboard"`))

  const names = ['kwt-game-web.tar.gz', 'kwt-host.tar.gz', 'kwt-web-release.json']
  for (const name of names) await place(join(target, name), join(bucket, name))
  await place(new URL('../network/integration.md', import.meta.url), join(bucket, 'README.md'))
  const files = []
  for (const file of [...names, 'README.md']) {
    const path = join(bucket, file)
    files.push({ file, bytes: (await stat(path)).size, sha256: await sha256(path) })
  }
  const sums = files.map(f => `${f.sha256}  ${f.file}\n`).join('')
  await writeFile(join(bucket, 'SHA256SUMS'), sums)
  files.push({ file: 'SHA256SUMS', bytes: sums.length, sha256: await sha256(join(bucket, 'SHA256SUMS')) })

  await mkdir(join(site, 'artifacts'), { recursive: true })
  await writeFile(join(site, 'artifacts/index.html'), page(commit, files))
  await writeFile(join(site, 'artifacts/latest.json'), JSON.stringify({ commit, files }, null, 2) + '\n')
  // Only names that contain a content hash can be kept without checking.
  await writeFile(join(site, '_headers'), `/*
  X-Content-Type-Options: nosniff
/kilowatt_tycoon-*
  Cache-Control: public, max-age=31536000, immutable
/splash-*
  Cache-Control: public, max-age=31536000, immutable
`)
  for (const name of ['worker.mjs', 'leaderboard.mjs']) await place(new URL(name, import.meta.url), join(out, name))
  await writeFile(join(out, 'release.mjs'),
    `export const commit = ${JSON.stringify(commit)}\nexport const large = ${JSON.stringify(large, null, 2)}\nexport const types = ${JSON.stringify(types, null, 2)}\n`)
  await writeFile(join(out, 'wrangler.json'), JSON.stringify({
    // The deploy passes the name of the Worker that already owns the domains.
    name: 'local-preview',
    main: 'worker.mjs',
    compatibility_date: '2026-12-01',
    workers_dev: false,
    preview_urls: false,
    keep_vars: true,
    assets: { directory: 'site' },
    r2_buckets: [{ binding: 'BUILDS', bucket_name: BUCKET }],
    durable_objects: { bindings: [{ name: 'LEADERBOARD', class_name: 'Leaderboard' }] },
    migrations: [{ tag: 'v1', new_sqlite_classes: ['Leaderboard'] }],
    ratelimits: [{ name: 'SUBMISSIONS', namespace_id: '2002', simple: { limit: 20, period: 60 } }],
  }, null, 2) + '\n')
  return { large, files }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { large, files } = await build(...process.argv.slice(2))
  console.log(`${Object.keys(large).length} game files and ${files.length} downloads go to R2`)
}
