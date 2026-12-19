// A consumer installs the actual package in an otherwise empty project.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'

export function installHost(t, root) {
  const archive = resolve(root, process.env.KWT_HOST_ARCHIVE ?? 'target/kwt-host.tar.gz')
  const cwd = mkdtempSync(join(tmpdir(), 'kwt-embed-'))
  t.after(() => rmSync(cwd, { recursive: true, force: true }))
  writeFileSync(join(cwd, 'package.json'), '{"name":"embed","private":true,"type":"module"}')
  const args = ['install', '--offline', '--ignore-scripts', '--no-audit', '--no-fund', '--no-save', archive]
  if (process.env.npm_execpath) execFileSync(process.execPath, [process.env.npm_execpath, ...args], { cwd })
  else execFileSync('npm', args, { cwd })
  return join(cwd, 'node_modules/@kwt/host')
}

// Sharing the compiled code is safe. Import a fresh instance of the
// generated glue for each restart so Wasm memory cannot leak across runs.
export function installedCompany(t, root) {
  const dir = installHost(t, root)
  const url = pathToFileURL(join(dir, 'kwt_host.js'))
  const module = new WebAssembly.Module(readFileSync(join(dir, 'kwt_host_bg.wasm')))
  let instance = 0
  return async () => {
    url.searchParams.set('instance', String(++instance))
    const { initSync, GameCompany } = await import(url.href)
    initSync({ module })
    return GameCompany
  }
}
