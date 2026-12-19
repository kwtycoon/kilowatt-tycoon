#!/bin/sh
# Install the actual archive as an offline consumer. No project imports,
# development symlinks or browser DOM types may mask a packaging error.
set -eu
cd "$(dirname "$0")/../.."
out=${CARGO_TARGET_DIR:-target}
archive=$(cd "$out" && pwd)/kwt-host.tar.gz
compiler=${TSC:-"$PWD/v2/node_modules/.bin/tsc"}
checks="$PWD/tools/network"
check=$(mktemp -d "${TMPDIR:-/tmp}/kwt-package.XXXXXX")
trap 'rm -rf "$check"' EXIT
cd "$check"
printf '{"name":"kwt-integration-check","private":true,"type":"module"}\n' > package.json
npm install --offline --ignore-scripts --no-audit --no-fund --no-save "$archive"
cat > consumer.ts <<'TS'
import { initSync, GameCompany, OcppStation, OcpiCpo, release_manifest } from '@kwt/host'
import module from '@kwt/host/module.wasm'
initSync({ module })
export function start(configs: string) {
  const company = GameCompany.live('trial', Date.now(), configs)
  const clock: string = company.clock()
  const due: bigint = company.ticks_due(Date.now())
  company.set_utc_offset(1, 0)
  const charger = JSON.parse(company.equipment())[0].id
  const station = new OcppStation(company, JSON.stringify(charger), 'ocpp2.0.1')
  const cpo = new OcpiCpo(company, '{}')
  const first: string = company.snapshot_since(0n)
  const report: string = company.business_report()
  const manifest: string = release_manifest()
  return { company, station, cpo, clock, due, first, report, manifest }
}
TS
"$compiler" --target es2022 --lib ES2022,WebWorker --module nodenext --strict --noEmit consumer.ts
node --input-type=module <<'JS'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { initSync, release_manifest } from '@kwt/host'
const manifestUrl = new URL(import.meta.resolve('@kwt/host/manifest.json'))
const { bindings, ...compatibility } = JSON.parse(readFileSync(manifestUrl))
for (const guide of ['README.md', 'PROTOCOL_SUPPORT.md']) {
  const text = readFileSync(new URL(guide, manifestUrl), 'utf8')
  for (const [, link] of text.matchAll(/\]\(([^)]+)\)/g)) {
    if (link.startsWith('https://')) continue
    assert.ok(!link.startsWith('../'), 'link leaves the installed package: ' + link)
    readFileSync(new URL(link, manifestUrl))
  }
}
assert.equal(JSON.parse(readFileSync(new URL('package.json', manifestUrl))).version, compatibility.company)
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
node node_modules/@kwt/host/smoke.mjs
# Run from outside node_modules as a new application using only the public package.
cp -R node_modules/@kwt/host/examples .
cp "$checks/test-connected.mjs" "$checks/test-routing.mjs" "$checks/protocol-fixture.mjs" \
    "$checks/test-recovery.mjs" "$checks/test-billing.mjs" .
node examples/protocol-host.mjs
node examples/scenario.mjs > scenario.json
node --input-type=module <<'JS'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
const run = JSON.parse(readFileSync('scenario.json'))
assert.equal(run.replay_matched, true)
assert.notEqual(run.early.events_sha256, run.late.events_sha256)
console.log('Restored two-site scenario matched all', run.early.event_count, 'events and totals')
JS
node --test test-connected.mjs test-routing.mjs test-recovery.mjs test-billing.mjs
