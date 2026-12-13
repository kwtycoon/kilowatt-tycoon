// Convert the regular Trunk build into an offline MV3 game. Keep the
// launcher's markup, hashed bindings, packs and game assets in lockstep.
import { execFileSync } from 'node:child_process'
import { cp, mkdir, mkdtemp, readFile, readdir, rename, rm, writeFile } from 'node:fs/promises'
import { basename, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'

const repo = fileURLToPath(new URL('../../../', import.meta.url))
const target = join(repo, 'target')
const web = resolve(process.env.KWT_VIEWER_ENGINE ?? join(target, 'kwt-extension-web'))
if (!process.env.KWT_VIEWER_ENGINE) {
  execFileSync('trunk', ['build', '--release', '--dist', web], {
    cwd: repo, stdio: 'inherit', env: { ...process.env, NO_COLOR: 'true' },
  })
}
const index = await readFile(join(web, 'index.html'), 'utf8')
const bindings = index.match(/<script>\s*(async function loadGame\(compileEngine\)[\s\S]*?)<\/script>/)?.[1]
const loading = index.match(/<section id="game-launch"[\s\S]*?<aside id="model-retry"[\s\S]*?<\/aside>/)?.[0]
if (!bindings || !loading || !bindings.includes('compileEngine("/')) throw Error('Expected the current Trunk launcher')
if (/<script|\son[a-z]+=|https?:\/\//i.test(loading)) throw Error('Unexpected executable or external launch markup')
await mkdir(target, { recursive: true })
const stage = await mkdtemp(join(target, 'kwt-mv3-'))
const game = join(stage, 'game')
const destination = join(target, 'kwt-extension')
try {
  const copy = (path, filter) => cp(join(web, path), join(game, path), { recursive: true, filter })
  const plain = file => !file.endsWith('.gz')
  const files = await readdir(web)
  const runtime = files.filter(name => /^kilowatt_tycoon-[a-f0-9]+(?:_bg\.wasm|\.js)$/.test(name))
  if (runtime.length !== 2 || !runtime.every(name => bindings.includes(name))) throw Error('Missing game entry points')
  await mkdir(game)
  // The ordinary optimized 3D assets, local feeds and F6 art are sufficient.
  // No marketing, CDN-backed analysis, duplicate gzip files or HD copies.
  for (const path of [...runtime, ...files.filter(name => name === 'snippets'), 'LICENSE', 'NOTICE.md', 'v2', 'assets']) {
    await copy(path, file => {
      if (!plain(file)) return false
      if (path !== 'assets') return true
      if (file.startsWith(join(web, 'assets/js/')) && basename(file).endsWith('.js')) {
        if (file.includes('/js/site/')) return true
        return ['launch.js', 'audio.js', 'protocol_feed.js', 'protocol_model.js', 'kwwhat_report.js'].includes(basename(file))
      }
      return !['analytics', 'asset_preview.html', 'landing', 'landing.css'].includes(basename(file)) &&
        !/\.tiled-(project|session)$/.test(file)
    })
  }
  const loader = bindings.replaceAll('"/kilowatt_tycoon-', '"./kilowatt_tycoon-')
  await writeFile(join(game, 'start.js'), loader + `
const siteOpening = true
if (location.hash.startsWith('#embed=')) {
  launchGame(loadGame, siteOpening)
} else {
  document.body.textContent = 'Open Kilowatt Tycoon from a location.'
}
`)
  const panel = loading.replace(/data-(packed|full)="[^"]*"/g, '')
  await writeFile(join(game, 'index.html'), `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; object-src 'none'; img-src 'self' data: blob:; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; base-uri 'none'">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Kilowatt Tycoon</title>
<link rel="stylesheet" href="assets/css/launch.css">
<link rel="stylesheet" href="assets/css/protocol_feed.css">
<style>
html,body { margin:0; width:100%; height:100%; overflow:hidden; background:#09111b; color:white }
body.game-mode > canvas { display:block; width:100%!important; height:100%!important; touch-action:none }
[data-do="bundle"],[data-do="analyze"] { display:none!important }
</style>
</head>
<body class="game-mode">
${panel}
<script src="assets/js/audio.js"></script>
<script src="assets/js/launch.js"></script>
<script type="module" src="assets/js/protocol_feed.js"></script>
<script src="start.js"></script>
</body>
</html>
`)
  await build({
    root: join(repo, 'v2/site-import/demo'), base: './', configFile: false, publicDir: false, logLevel: 'warn',
    define: { __GAME_URL__: JSON.stringify('../game/index.html'), __ADAPTER__: false },
    build: { outDir: join(stage, 'locations'), emptyOutDir: true },
  })
  const manifest = {
    manifest_version: 3, name: 'Kilowatt Tycoon · Site import', version: '1.0.0',
    action: { default_title: 'Choose a charging location' },
    background: { service_worker: 'worker.js' },
    content_security_policy: { extension_pages: "script-src 'self' 'wasm-unsafe-eval'; object-src 'self'" },
  }
  await writeFile(join(stage, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n')
  await writeFile(join(stage, 'worker.js'),
    "chrome.action.onClicked.addListener(() => chrome.tabs.create({ url: chrome.runtime.getURL('locations/index.html') }))\n")
  // Replace only output generated by this command, after staging succeeds.
  try {
    const old = JSON.parse(await readFile(join(destination, 'manifest.json'), 'utf8'))
    if (old.name !== manifest.name) throw Error('Unexpected package in ' + destination)
    await rm(destination, { recursive: true })
  } catch (error) {
    if (error.code !== 'ENOENT') throw error
  }
  await rename(stage, destination)
  console.log('Unpacked extension', destination)
} finally {
  await rm(stage, { recursive: true, force: true })
}
