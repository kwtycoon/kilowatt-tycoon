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

function sample(emspTap = '# tests 17\n# pass 17\n# fail 0\n') {
  return evidence(manifest, {
    source, kit: '0.10.0', emspTap,
    runs: manifest.protocols.ocpp.map(version => ({
      version, csms: 'c'.repeat(40), library: '2.0.0', denied: 1, callbacks: 4,
      profile_updates_w: [3500, 11500],
      call_errors: version === 'ocpp2.0.1' ? [
        { station: 'OCPP-E01-2-1', action: 'ClearedChargingLimit', code: 'NotImplemented' },
      ] : [],
      initial: [138, 19.32, 10.9, 11, 0], limited: [20, 137.32, 10.9, 11, 0],
      rows: [
        ['E01-1-1', 3034.444, 137], ['E01-1-2', 5000, 225], ['E01-2-1', 500, 22], ['E01-2-2', 284.167, 13],
      ].map(([uid, wh, cents]) => ({ uid, connector: 1, attempt: 1, session: 1, transaction: 1, registers: 3, wh, cents })),
    })),
  })
}

test('accept a complete report with scoped transaction numbers', () => {
  const report = sample()
  assert.deepEqual(checkEvidence(manifest, structuredClone(report), source), report)
})

test('require a full eMSP run and retain only the passing count', () => {
  assert.throws(() => sample(''), /Incomplete independent eMSP suite/)
  assert.throws(() => sample('# tests 18\n# pass 17\n# skipped 1\n'), /Incomplete independent eMSP suite/)
  const report = sample('TAP version 13\n# private diagnostic\n# tests 18\n# pass 18\n')
  assert.equal(report.emsp.passed, 18)
  assert.ok(!JSON.stringify(report).includes('private diagnostic'))
})

test('a browser may also clear the DC operator limit', () => {
  const report = sample()
  report.runs[1].call_errors.unshift({ ...report.runs[1].call_errors[0], station: 'OCPP-E01-1-1' })
  assert.throws(() => checkEvidence(manifest, report, source))
  report.browser = 'chromium'
  checkEvidence(manifest, report, source)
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
  ['absent eMSP suite', r => { delete r.emsp.passed }],
  ['truncated eMSP suite', r => { r.emsp.passed-- }],
  ['missing restored charging profile', r => { r.runs[1].profile_updates_w.pop() }],
  ['hidden peer failure', r => { r.runs[1].call_errors.length = 0 }],
  ['different peer error', r => { r.runs[1].call_errors[0].code = 'InternalError' }],
  ['missing peer revision', r => { delete r.runs[0].csms }],
  ['missing callback', r => { r.runs[1].callbacks-- }],
  ['wrong power', r => { r.runs[0].limited[0] = 60 }],
  ['cabinet rating as delivered power', r => { r.runs[0].initial[2] = 11.5 }],
  ['vehicle draw as restored profile', r => { r.runs[1].profile_updates_w[1] = 10900 }],
  ['energy at the cabinet rating with the same bill', r => { r.runs[1].rows[3].wh = 297.083 }],
  ['duplicate receipt', r => { r.runs[0].rows[1] = r.runs[0].rows[0] }],
  ['missing reading', r => { delete r.runs[1].rows[2].wh }],
]) {
  test('reject ' + field, () => {
    const report = sample()
    mutate(report)
    assert.throws(() => checkEvidence(manifest, report, source))
  })
}
