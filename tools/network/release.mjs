// Derive compatibility metadata from the linked authority, never from git HEAD.
// A dirty checkout and two releases with the same version have distinct hashes.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { readFile, writeFile, stat, readdir, rename } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

const [, , mode, output] = process.argv
const root = resolve(output)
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
const bindings = ['kwt_host.js', 'kwt_host_bg.wasm', 'kwt_host.d.ts', 'kwt_host_bg.wasm.d.ts', 'module.d.ts']

// These two guides also live in the source tree. Keep the installed
// guides and examples usable offline, and link source-only files back to
// the revision that packaged them. Source tarballs may have no .git.
async function packageGuides() {
  let ref = 'v2'
  try {
    ref = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  } catch {}
  const source = 'https://github.com/kwtycoon/kilowatt-tycoon/blob/' + ref + '/spec/'
  for (const [from, to] of [['PROTOCOL_INTEGRATION.md', 'README.md'], ['PROTOCOL_SUPPORT.md', 'PROTOCOL_SUPPORT.md']]) {
    const text = await readFile(new URL('../../spec/' + from, import.meta.url), 'utf8')
    const installed = text.replace(/\]\(([^)]+)\)/g, (_, link) => {
      const [name] = link.split('#')
      if (!name || name === 'PROTOCOL_SUPPORT.md') return '](' + link + ')'
      if (name === 'PROTOCOL_INTEGRATION.md') return '](' + link.replace(name, 'README.md') + ')'
      if (name.startsWith('../examples/connected/')) return '](' + link.replace('../examples/connected/', 'examples/') + ')'
      return '](' + new URL(link, source).href + ')'
    })
    await writeFile(join(root, to), installed)
  }
}

if (mode === 'host') {
  await packageGuides()
  const { initSync, release_manifest } = await import(pathToFileURL(join(root, 'kwt_host.js')))
  const module = await WebAssembly.compile(await readFile(join(root, 'kwt_host_bg.wasm')))
  initSync({ module })
  const info = JSON.parse(release_manifest())
  info.bindings = await Promise.all(bindings.map(file => fingerprint(root, file)))
  await write(join(root, 'manifest.json'), info)
  const path = join(root, 'package.json')
  const pkg = JSON.parse(await readFile(path))
  pkg.version = info.company
  await write(path, pkg)
} else if (mode === 'pair' || mode === 'verify') {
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
    console.log('Verified game and host bindings, entry point and archives in ' + manifest)
  }
} else {
  throw new Error('Expected host, pair or verify and output directory')
}
