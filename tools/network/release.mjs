// Derive compatibility metadata from the linked authority, never from git HEAD.
// A dirty checkout and two releases with the same version have distinct hashes.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { readFile, writeFile, stat, readdir, rename } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const [, , mode, output] = process.argv
const root = resolve(output)
const commit = /^[0-9a-f]{40}$/
async function fingerprint(directory, file) {
  const path = join(directory, file)
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(path)) hash.update(chunk)
  return { file, bytes: (await stat(path)).size, sha256: hash.digest('hex') }
}
async function write(path, data) {
  await writeFile(path + '.tmp', JSON.stringify(data, null, 2) + '\n')
  await rename(path + '.tmp', path)
}
const bindings = ['package.json', 'kwt_host.js', 'kwt_host_bg.wasm', 'kwt_host.d.ts', 'kwt_host_bg.wasm.d.ts', 'module.d.ts', 'api.d.mts',
  'index.mjs', 'index.d.mts', 'contract.mjs', 'contract.d.mts', 'embedding.schema.json',
  'sdk.mjs', 'sdk.d.mts', 'encode.mjs', 'examples/scenario.mjs', 'examples/protocol-host.mjs', 'examples/dispatch.mjs',
  'examples/node.mjs', 'examples/node.d.mts', 'examples/runtime.mjs', 'examples/wasm-host.mjs',
  'examples/protocol-group.mjs', 'examples/protocol-routes.mjs', 'examples/serve.mjs', 'examples/serve.d.mts', 'examples/online.mjs',
  'examples/native.mjs', 'examples/connect.js']

// These guides also live in the source tree. Keep the installed
// guides and examples usable offline, and link source-only files back to
// the revision that packaged them. Source tarballs may have no .git.
async function packageGuides() {
  let ref = 'v2'
  try {
    ref = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  } catch {}
  const source = 'https://github.com/kwtycoon/kilowatt-tycoon/blob/' + ref + '/spec/'
  const guides = new Map([
    ['PROTOCOL_INTEGRATION.md', 'README.md'],
    ['PROTOCOL_SUPPORT.md', 'PROTOCOL_SUPPORT.md'],
    ['EMBEDDING.md', 'EMBEDDING.md'],
  ])
  for (const [from, to] of guides) {
    let text = await readFile(new URL('../../spec/' + from, import.meta.url), 'utf8')
    if (from === 'EMBEDDING.md' && commit.test(ref)) {
      // The standalone guide pins a known example. An installed guide must
      // use the same Rust checkout as this particular Wasm guest.
      text = text.replace(/^(kwt-company = .*?rev = ")[0-9a-f]{40}"/m, (_, prefix) => prefix + ref + '"')
    }
    const installed = text.replace(/\]\(([^)]+)\)/g, (_, link) => {
      const [name] = link.split('#')
      if (!name || name === 'embedding.schema.json') return '](' + link + ')'
      if (guides.has(name)) return '](' + link.replace(name, guides.get(name)) + ')'
      if (name.startsWith('../examples/connected/')) return '](' + link.replace('../examples/connected/', 'examples/') + ')'
      return '](' + new URL(link, source).href + ')'
    })
    await writeFile(join(root, to), installed)
  }
  return ref
}

// Share the exact generated classes with the initialized Node entry.
// Its consumers need no browser or WebAssembly globals in tsconfig.
async function splitTypes() {
  const file = join(root, 'kwt_host.d.ts')
  const source = await readFile(file, 'utf8')
  const loader = source.indexOf('export type InitInput =')
  assert.ok(loader > 0, 'Expected wasm-bindgen loader declarations')
  const api = source.slice(0, loader)
  for (const name of ['GameCompany', 'OcppStation', 'OcpiCpo', 'OpenAdrVen', 'release_manifest']) {
    assert.ok(api.includes(' ' + name), 'Missing generated declaration for ' + name)
  }
  await writeFile(join(root, 'api.d.mts'), '/// <reference lib="esnext.disposable" />\n' + api)
  await writeFile(file, "export * from './api.mjs'\n" + source.slice(loader))
}

if (mode === 'host') {
  await splitTypes()
  const revision = await packageGuides()
  const { initSync, release_manifest } = await import(pathToFileURL(join(root, 'kwt_host.js')))
  const module = await WebAssembly.compile(await readFile(join(root, 'kwt_host_bg.wasm')))
  initSync({ module })
  const info = JSON.parse(release_manifest())
  const { buildContract } = await import('./contract.mjs')
  await buildContract(root, info)
  const path = join(root, 'package.json')
  const pkg = JSON.parse(await readFile(path))
  pkg.version = info.company
  if (commit.test(revision)) pkg.gitHead = revision
  await write(path, pkg)
  info.bindings = await Promise.all(bindings.map(file => fingerprint(root, file)))
  await write(join(root, 'manifest.json'), info)
} else if (['pair', 'verify', 'record-peers', 'verify-peers'].includes(mode)) {
  const host = join(root, 'kwt-host')
  const info = JSON.parse(await readFile(join(host, 'manifest.json')))
  assert.deepEqual(await Promise.all(bindings.map(file => fingerprint(host, file))), info.bindings)
  const game = join(root, 'kwt-game-web')
  const entries = await readdir(game)
  assert.ok(entries.includes('index.html'), 'Missing game entry point')
  for (const suffix of ['.js', '_bg.wasm', '.d.ts']) {
    if (!entries.some(file => file.startsWith('kilowatt_tycoon-') && file.endsWith(suffix))) {
      throw new Error('Missing game binding ' + suffix)
    }
  }
  const files = entries.filter(file => file === 'index.html' || /^kilowatt_tycoon-.*\.(js|wasm|d\.ts)$/.test(file)).sort()
  info.browser = await Promise.all(files.map(file => fingerprint(game, file)))
  info.packages = await Promise.all(['kwt-host.tar.gz', 'kwt-game-web.tar.gz'].map(file => fingerprint(root, file)))
  const manifest = join(root, 'kwt-web-release.json')
  if (mode === 'pair') {
    await write(manifest, info)
    console.log('Game and host release manifest written to ' + manifest)
  } else {
    assert.deepEqual(info, JSON.parse(await readFile(manifest)))
    // The browser serves the unpacked game. Its asset packs, compressed
    // engine and protocol viewer must match the archive tested by the host.
    const compare = fileURLToPath(new URL('./verify_archives.py', import.meta.url))
    execFileSync('python3', [compare, root], { stdio: 'inherit' })
    console.log('Verified game and host bindings, entry point and archives in ' + manifest)
    if (mode === 'record-peers' || mode === 'verify-peers') await peers(info, host)
  }
} else {
  throw new Error('Expected host, pair, verify, record-peers or verify-peers and output directory')
}

async function peers(manifest, host) {
  const { checkEvidence, evidence } = await import('./interop/evidence.mjs')
  const file = join(root, 'kwt-interop.json')
  const { gitHead } = JSON.parse(await readFile(join(host, 'package.json')))
  let report
  if (mode === 'record-peers') {
    const [work, kit, browser] = process.argv.slice(4)
    const original = JSON.parse(await readFile(join(work, 'input.json')))
    assert.deepEqual(manifest, original, 'Release changed during independent peer testing')
    const runs = JSON.parse(await readFile(join(work, 'runs.json')))
    const emspTap = await readFile(join(work, 'emsp.tap'), 'utf8')
    report = evidence(manifest, { source: gitHead, browser, kit, emspTap, runs })
  } else {
    try {
      report = JSON.parse(await readFile(file))
    } catch (error) {
      throw new Error('Missing or unreadable independent peer results. Run sh tools/network/interop/run.sh for this pair.', { cause: error })
    }
  }
  checkEvidence(manifest, report, gitHead)
  if (mode === 'record-peers') await write(file, report)
  for (const run of report.runs) {
    console.log('Passed', run.version, report.csms, run.csms, 'with', run.rows.length, 'receipts')
    for (const { station, action, code } of run.call_errors) {
      console.log('Peer limitation', station, action, code)
    }
  }
  console.log('Passed OCPI', report.emsp.protocol, report.emsp.name, report.emsp.version, report.emsp.passed, 'eMSP tests')
  console.log('Peer evidence', report.tested_at, 'for host', report.host_sha256)
}
