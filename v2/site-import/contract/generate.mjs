// Compile the browser checks at build time. MV3 forbids runtime code
// generation, and the ordinary Rust / Trunk build needs no Node packages.
import { readFile, writeFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import Ajv from 'ajv'
import standalone from 'ajv/dist/standalone/index.js'
import { compileFromFile } from 'json-schema-to-typescript'
import { build } from 'vite'

const banner = '// Generated from the v1 schemas by npm run contract. Edit the schemas, then regenerate.'
const file = path => fileURLToPath(new URL(path, import.meta.url))
async function emit(path, source) {
  if (process.argv.includes('--check')) {
    if (await readFile(file(path), 'utf8') !== source) throw Error('Run npm run contract to update ' + path)
  } else await writeFile(file(path), source)
}

await emit('./v1/index.d.ts', await compileFromFile(file('./v1/messages.schema.json'), {
  bannerComment: banner, style: { singleQuote: true, semi: false }, unknownAny: true,
}))

const snapshot = JSON.parse(await readFile(file('./v1/snapshot.schema.json'), 'utf8'))
const ajv = new Ajv({ code: { source: true, esm: true }, inlineRefs: false, messages: false })
ajv.addSchema(snapshot, 'snapshot.schema.json')
// Validate the two shapes separately to return the first useful field
// instead of a generic oneOf failure on the whole object.
const source = standalone(ajv, {
  checkSite: 'snapshot.schema.json#/definitions/Site',
  checkLocation: 'snapshot.schema.json#/definitions/Location',
})
const entry = file('./standalone.js')
const built = await build({
  configFile: false, publicDir: false, logLevel: 'error',
  plugins: [{ name: 'site-schema', resolveId: id => id === entry ? id : null,
    load: id => id === entry ? source : null }],
  build: { write: false, lib: { entry, formats: ['es'] }, minify: true,
    commonjsOptions: { include: [/node_modules/, /standalone\.js/], transformMixedEsModules: true } },
})
const [module] = (Array.isArray(built) ? built[0] : built).output
if (module.imports.length || module.dynamicImports.length) throw Error('Expected a standalone browser validator')
await emit('../../../assets/js/site/schema.generated.js', banner + '\n' + module.code)
