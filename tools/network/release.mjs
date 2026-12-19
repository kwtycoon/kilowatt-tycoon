// Derive compatibility metadata from the linked authority, never from git HEAD.
// A dirty checkout and two releases with the same version have distinct hashes.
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
if (mode === 'host') {
  const { initSync, release_manifest } = await import(pathToFileURL(join(root, 'kwt_host.js')))
  const module = await WebAssembly.compile(await readFile(join(root, 'kwt_host_bg.wasm')))
  initSync({ module })
  const info = JSON.parse(release_manifest())
  const files = ['kwt_host.js', 'kwt_host_bg.wasm', 'kwt_host.d.ts', 'kwt_host_bg.wasm.d.ts', 'module.d.ts']
  info.bindings = await Promise.all(files.map(file => fingerprint(root, file)))
  await write(join(root, 'manifest.json'), info)
  const path = join(root, 'package.json')
  const pkg = JSON.parse(await readFile(path))
  pkg.version = info.company
  await write(path, pkg)
} else if (mode === 'pair') {
  const info = JSON.parse(await readFile(join(root, 'kwt-host/manifest.json')))
  const game = join(root, 'kwt-game-web')
  const entries = await readdir(game)
  for (const suffix of ['.js', '_bg.wasm', '.d.ts']) {
    if (!entries.some(file => file.startsWith('kilowatt_tycoon-') && file.endsWith(suffix))) {
      throw new Error('Missing game binding ' + suffix)
    }
  }
  const files = entries.filter(file => file === 'index.html' || /^kilowatt_tycoon-.*\.(js|wasm|d\.ts)$/.test(file)).sort()
  info.browser = await Promise.all(files.map(file => fingerprint(game, file)))
  info.packages = await Promise.all(['kwt-host.tar.gz', 'kwt-game-web.tar.gz'].map(file => fingerprint(root, file)))
  await write(join(root, 'kwt-web-release.json'), info)
  console.log('Game and host release manifest written to ' + join(root, 'kwt-web-release.json'))
} else {
  throw new Error('Expected host or pair and output directory')
}
