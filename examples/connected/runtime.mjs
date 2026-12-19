// Private Node process only. Resolve the binary from the installed package.
import { readFileSync } from 'node:fs'
import { initSync } from '@kwt/host'

const binary = readFileSync(new URL(import.meta.resolve('@kwt/host/module.wasm')))
initSync({ module: new WebAssembly.Module(binary) })
export { GameCompany, OcppStation, OcpiCpo, release_manifest } from '@kwt/host'
