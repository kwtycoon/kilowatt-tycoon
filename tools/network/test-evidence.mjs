// Synthetic fixtures exercise the checker only. They never write a peer report.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { checkEvidence, evidence } from './interop/evidence.mjs'

const source = 'e'.repeat(40)
const manifest = {
  packages: [
    { file: 'kwt-host.tar.gz', sha256: 'a'.repeat(64) },
    { file: 'kwt-game-web.tar.gz', sha256: 'b'.repeat(64) },
  ],
  protocols: { ocpp: ['ocpp1.6', 'ocpp2.0.1'], ocpi: '2.3.0' },
}

function sample() {
  return evidence(manifest, {
    source, kit: '0.10.0',
    runs: manifest.protocols.ocpp.map(version => ({
      version, csms: 'c'.repeat(40), library: '2.0.0', denied: 1, callbacks: 4,
      initial: [138, 19.32, 11.5, 11.5, 0], limited: [20, 137.32, 11.5, 11.5, 0],
      rows: [
        ['E01-1-1', 3034.444, 137], ['E01-1-2', 5000, 225], ['E01-2-1', 500, 22], ['E01-2-2', 297.083, 13],
      ].map(([uid, wh, cents]) => ({ uid, connector: 1, attempt: 1, session: 1, transaction: 1, registers: 3, wh, cents })),
    })),
  })
}

test('accept a complete report with scoped transaction numbers', () => {
  const report = sample()
  assert.deepEqual(checkEvidence(manifest, structuredClone(report), source), report)
})

for (const [field, mutate] of [
  ['source revision', r => { r.source = 'a'.repeat(40) }],
  ['mixed peers', r => { r.runs[1].csms = 'd'.repeat(40) }],
  ['wrong charge', r => { r.runs[0].rows[0].cents++ }],
  ['wrong session', r => { r.runs[1].rows[0].session++ }],
  ['host digest', r => { r.host_sha256 = 'd'.repeat(64) }],
  ['game digest', r => { r.game_sha256 = 'a'.repeat(64) }],
  ['absent OCPP version', r => r.runs.pop()],
  ['repeated OCPP version', r => { r.runs[0] = r.runs[1] }],
  ['wrong OCPI version', r => { r.emsp.protocol = '2.2.1' }],
  ['missing peer revision', r => { delete r.runs[0].csms }],
  ['missing callback', r => { r.runs[1].callbacks-- }],
  ['wrong power', r => { r.runs[0].limited[0] = 60 }],
  ['duplicate receipt', r => { r.runs[0].rows[1] = r.runs[0].rows[0] }],
  ['missing reading', r => { delete r.runs[1].rows[2].wh }],
]) {
  test('reject ' + field, () => {
    const report = sample()
    mutate(report)
    assert.throws(() => checkEvidence(manifest, report, source))
  })
}
