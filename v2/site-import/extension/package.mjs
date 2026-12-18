// Ship the same local game tested by test:extension, a standalone SDK,
// schemas, typed API, fixtures and the integration guides.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cp, mkdir, mkdtemp, readFile, readdir, rename, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'
import { VERSION } from '../index.mjs'

const repo = fileURLToPath(new URL('../../../', import.meta.url))
const root = join(repo, 'v2/site-import')
const out = join(repo, 'target')
const stage = await mkdtemp(join(out, 'kwt-bundle-'))
const name = 'kwt-site-import-v' + VERSION + '.zip'
const path = file => join(stage, file)
const sha = async file => createHash('sha256').update(await readFile(file)).digest('hex')
const docs = ['BROWSER_PLUGIN.md', 'CSMS_INTEGRATION.md', 'BROWSER_VIEWER.md', 'VIEWER_LOCAL.md']

function guide(markdown) {
  // Keep all integration references local. Extra source links point back
  // to the project so the kit need not include the entire Rust checkout.
  return markdown.replace(/\]\(([^)]+)\)/g, (match, ref) => {
    if (/^https?:|^#/.test(ref) || docs.includes(ref.split('#')[0])) return match
    let url
    if (ref.startsWith('../v2/site-import/contract/') || ref === '../v2/site-import/client.mjs') {
      url = ref.replace('../v2/site-import/', '../sdk/')
    } else if (ref.startsWith('../assets/js/site/') || ref.startsWith('../assets/maps/')) {
      url = ref.replace('../assets/', '../extension/game/assets/')
    } else {
      url = 'https://github.com/kwtycoon/kilowatt-tycoon/tree/v2/' +
        (ref.startsWith('../') ? ref.slice(3) : 'spec/' + ref)
    }
    return '](' + url + ')'
  })
}

try {
  await cp(join(out, 'kwt-extension'), path('extension'), { recursive: true })
  const game = path('extension/game')
  const wasm = (await readdir(game)).find(file => file.endsWith('_bg.wasm'))
  if (!wasm) throw Error('Missing WebAssembly game')
  const site = 'assets/js/site'
  for (const file of await readdir(join(repo, site))) {
    if (await sha(join(game, site, file)) !== await sha(join(repo, site, file))) {
      throw Error('Rebuild the web game before packaging ' + file)
    }
  }
  await build({
    configFile: false, publicDir: false, logLevel: 'error',
    build: { outDir: path('sdk'), emptyOutDir: true, target: 'es2022',
      lib: { entry: join(root, 'index.mjs'), formats: ['es'], fileName: () => 'index.mjs' } },
  })
  for (const file of ['client.mjs', 'index.d.mts', 'contract/v1']) {
    await cp(join(root, file), path('sdk/' + file), { recursive: true })
  }
  await mkdir(path('docs'))
  for (const file of docs) {
    await writeFile(path('docs/' + file), guide(await readFile(join(repo, 'spec', file), 'utf8')))
  }
  await cp(join(root, 'extension/README.md'), path('README.md'))
  await cp(join(repo, 'LICENSE'), path('LICENSE'))
  const files = {}
  for (const file of ['extension/game/' + wasm, 'sdk/index.mjs', 'sdk/contract/v1/index.d.ts',
    'sdk/contract/v1/snapshot.schema.json', 'sdk/contract/v1/messages.schema.json']) {
    files[file] = await sha(path(file))
  }
  await writeFile(path('BUILD.json'), JSON.stringify({ contract_version: VERSION, sha256: files }, null, 2) + '\n')
  execFileSync('zip', ['-Xqr', name, 'extension', 'sdk', 'docs', 'README.md', 'LICENSE', 'BUILD.json'], { cwd: stage })
  await rename(path(name), join(out, name))
  await writeFile(join(out, name + '.sha256'), await sha(join(out, name)) + '  ' + name + '\n')
  console.log('Integration kit', join(out, name))
} finally {
  await rm(stage, { recursive: true, force: true })
}
