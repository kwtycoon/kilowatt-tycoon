#!/bin/sh
# Install the actual archive as an offline consumer. No project imports,
# development symlinks or browser DOM types may mask a packaging error.
set -eu
cd "$(dirname "$0")/../.."
out=${CARGO_TARGET_DIR:-target}
archive=$(cd "$out" && pwd)/kwt-host.tar.gz
compiler=${TSC:-"$PWD/v2/node_modules/.bin/tsc"}
checks="$PWD/tools/network"
node --test "$checks/test-evidence.mjs"
export KWT_BUILD_TOOLS="$PWD/v2/package.json"
check=$(mktemp -d "${TMPDIR:-/tmp}/kwt-package.XXXXXX")
trap 'rm -rf "$check"' EXIT
cd "$check"
printf '{"name":"kwt-integration-check","private":true,"type":"module"}\n' > package.json
npm install --offline --ignore-scripts --no-audit --no-fund --no-save "$archive"
for file in LICENSE NOTICE.md; do
    cmp "$checks/../../$file" "node_modules/@kwt/host/$file"
done
node --input-type=module <<'JS'
import assert from 'node:assert/strict'
// A location picker can use the contract before the simulation is loaded.
globalThis.WebAssembly = undefined
const { CampaignLocation, Layout, LOCATION_INFO } = await import('@kwt/host/contract')
assert.deepEqual(LOCATION_INFO[CampaignLocation.QuickChargeExpress].layouts, [Layout.Express, Layout.Edison])
assert.deepEqual(LOCATION_INFO[CampaignLocation.CanalStreet].layouts, [])
console.log('Loaded campaign locations without WebAssembly')
JS
cp "$checks/test-contract.ts" "$checks/test-contract.mjs" "$checks/test-dispatch.ts" .
cat > consumer.ts <<'TS'
import { initSync, GameCompany, OcppStation, OcpiCpo, release_manifest } from '@kwt/host'
import module from '@kwt/host/module.wasm'
initSync({ module })
export function start(configs: string) {
  const company = GameCompany.live('trial', Date.now(), configs)
  // The optional session policy also runs without Node or DOM APIs.
  company.join_player('consumer', Date.now())
  const opening: string = company.poll_player('consumer', Date.now(), '{}')
  const players: string = company.player_state()
  company.leave_player('consumer')
  const clock: string = company.clock()
  const due: bigint = company.ticks_due(Date.now())
  company.set_utc_offset(1, 0)
  const charger = JSON.parse(company.equipment())[0].id
  const station = new OcppStation(company, JSON.stringify(charger), 'ocpp2.0.1')
  const cpo = new OcpiCpo(company, '{}')
  const first: string = company.snapshot_since(0n)
  const report: string = company.business_report()
  const manifest: string = release_manifest()
  return { company, station, cpo, clock, due, first, report, manifest, opening, players }
}
TS
"$compiler" --target es2022 --lib ES2022,WebWorker --module nodenext --strict --noEmit consumer.ts test-contract.ts test-dispatch.ts
# Exercise the Node-only entry separately. A worker consumer requires no
# filesystem, Node types or additional Wasm initialization to load its types.
cat > node.ts <<'TS'
import { Host, serve, ProtocolGroup, ProtocolRoutes, Layout, OcppVersion, type CommandOutcome, type PollRequest } from '@kwt/host/node'
import { serve as servePage, type PlayerHost } from '@kwt/host/serve'
export function external(host: PlayerHost) { return servePage('./game', { host }) }
export async function embed(directory: string) {
  const host = Host.live({ networkId: 'test', sites: [{ site: 1, layout: Layout.Express }] })
  const link = await serve(directory, { host, port: 0 })
  const token = host.join(Date.now())
  const first: PollRequest = {}
  const grant: number = host.poll(token, Date.now(), first).control.revision
  const group = ProtocolGroup.attach(host.company, { ocpp: OcppVersion.V16, ocpi: { network_code: 'E01' } })
  const roamingOnly = (company: typeof host.company) => ProtocolGroup.attach(company,
    { ocpi: { emsp: { country_code: 'DE', party_id: 'ABC' } } })
  // @ts-expect-error CSMS admission needs an OCPP station
  ProtocolGroup.attach(host.company, { ocpi: {}, admission: 'ocpp' })
  const { cpo } = group
  for (const { id, outcome } of group.take(cpo)) {
    const result: CommandOutcome = outcome ?? group.execute(cpo, id, false)
    group.complete(cpo, id)
  }
  // @ts-expect-error incomplete player command must fail in the Node type surface too
  host.poll(token, Date.now(), { batch: { revision: 1, requests: [{ id: 1, intent: { command: {} } }] } })
  const routes = new ProtocolRoutes([{ network: host.network, code: 'E01', csms: 'central', emsp: 'partner', callbacks: [] }])
  const route = routes.open(host.network, 'partner', 'OCPI-E01', cpo)
  const saved: string = group.checkpoint(host.playerState())
  routes.close(route)
  link.close()
  return { group, grant, saved }
}
TS
"$compiler" --target es2022 --lib ES2022 --module nodenext --strict --noEmit \
  --typeRoots "$(dirname "$compiler")/../@types" --types node node.ts
node --input-type=module <<'JS'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { initSync, release_manifest } from '@kwt/host'
const manifestUrl = new URL(import.meta.resolve('@kwt/host/manifest.json'))
const { bindings, ...compatibility } = JSON.parse(readFileSync(manifestUrl))
const pkg = JSON.parse(readFileSync(new URL('package.json', manifestUrl)))
assert.equal(pkg.license, 'GPL-3.0-only')
for (const guide of ['README.md', 'PROTOCOL_SUPPORT.md', 'EMBEDDING.md']) {
  const text = readFileSync(new URL(guide, manifestUrl), 'utf8')
  if (guide === 'EMBEDDING.md' && pkg.gitHead) {
    assert.ok(text.includes('rev = "' + pkg.gitHead + '"'), 'Rust example and installed Wasm use different revisions')
  }
  for (const [, link] of text.matchAll(/\]\(([^)]+)\)/g)) {
    if (link.startsWith('https://')) continue
    assert.ok(!link.startsWith('../'), 'link leaves the installed package: ' + link)
    readFileSync(new URL(link, manifestUrl))
  }
}
assert.equal(pkg.version, compatibility.company)
assert.equal(compatibility.game, compatibility.company)
for (const { file, sha256, bytes } of bindings) {
  const body = readFileSync(new URL(file, manifestUrl))
  assert.equal(body.byteLength, bytes)
  assert.equal(createHash('sha256').update(body).digest('hex'), sha256)
}
const module = new WebAssembly.Module(readFileSync(new URL(import.meta.resolve('@kwt/host/module.wasm'))))
initSync({ module })
assert.deepEqual(JSON.parse(release_manifest()), compatibility)
console.log('Verified all host bindings, digests and compatibility metadata')
JS
# Compile the installed guide verbatim. This example must run on Node
# with no DOM libraries or imports from the application source tree.
node --input-type=module <<'JS'
import { readFileSync, writeFileSync } from 'node:fs'
const guide = readFileSync('node_modules/@kwt/host/EMBEDDING.md', 'utf8')
const sample = guide.match(/^```ts\n([\s\S]*?)^```$/m)
if (!sample) throw new Error('Missing embedding guide example')
writeFileSync('guide.ts', sample[1])
JS
"$compiler" --target es2022 --lib ES2022 --module nodenext --strict --outDir compiled \
  --typeRoots "$(dirname "$compiler")/../@types" --types node guide.ts
node compiled/guide.js > /dev/null
echo "Ran the installed TypeScript embedding guide"
# A Rust backend supplies its own compatibility information. Verify the
# HTTP entry point can run without importing the company's Wasm guest.
cp "$checks/test-serve.mjs" .
node --test test-serve.mjs
node node_modules/@kwt/host/smoke.mjs
# Run from outside node_modules as a new application using only the public package.
cp "$checks/test-connected.mjs" "$checks/test-routing.mjs" "$checks/protocol-fixture.mjs" \
    "$checks/test-recovery.mjs" "$checks/test-billing.mjs" "$checks/test-online.mjs" \
    "$checks/test-dispatch.mjs" .
node node_modules/@kwt/host/examples/protocol-host.mjs
node node_modules/@kwt/host/examples/dispatch.mjs
node node_modules/@kwt/host/examples/scenario.mjs > scenario.json
node --input-type=module <<'JS'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
const run = JSON.parse(readFileSync('scenario.json'))
assert.equal(run.replay_matched, true)
assert.notEqual(run.early.events_sha256, run.late.events_sha256)
console.log('Restored two-site scenario matched all', run.early.event_count, 'events and totals')
JS
node --test test-contract.mjs test-connected.mjs test-routing.mjs test-recovery.mjs test-billing.mjs test-online.mjs \
    test-dispatch.mjs
