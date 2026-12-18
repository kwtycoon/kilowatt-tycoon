// The mock and the optional credentials adapter both launch the ordinary
// Trunk game on a second origin. Neither is shipped with the game.
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { build, preview } from 'vite'
import { serve } from './server.mjs'

const host = '127.0.0.1'
const adapter = process.argv[2] ? await import(pathToFileURL(resolve(process.argv[2]))) : null
const listPort = Number(process.env.KWT_MOCK_PORT ?? (adapter ? 8790 : 8794))
const gamePort = Number(process.env.KWT_GAME_PORT ?? 8795)
const engine = resolve(process.env.KWT_VIEWER_ENGINE ?? '../target/kwt-mock-engine')
const demo = resolve('../target/kwt-site-list-' + listPort)
const base = { configFile: false, publicDir: false, logLevel: 'warn' }

if (!process.env.KWT_VIEWER_ENGINE) {
  execFileSync('trunk', ['build', '--dist', engine], {
    cwd: '..', stdio: 'inherit', env: { ...process.env, NO_COLOR: 'true' },
  })
}
if (!existsSync(resolve(engine, 'assets/js/site/opening.js'))) throw Error('Rebuild the web game with Trunk first')

const root = fileURLToPath(new URL('../demo/', import.meta.url))
const gameURL = 'http://' + host + ':' + gamePort + '/'
await build({
  ...base, root,
  define: { __GAME_URL__: JSON.stringify(gameURL), __ADAPTER__: Boolean(adapter) },
  build: { outDir: demo, emptyOutDir: true },
})
const game = await preview({
  ...base, root, appType: 'mpa', build: { outDir: engine },
  preview: { host, port: gamePort, strictPort: true, cors: false, headers: { 'Cache-Control': 'no-cache' } },
})
try {
  await serve(demo, adapter, listPort, gameURL)
  console.log('Locations    http://' + host + ':' + listPort + '/')
  console.log('Game         ' + gameURL)
} catch (error) {
  await game.close()
  throw error
}
