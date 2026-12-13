// A local fixture cannot satisfy this check. Only the independent-peer
// runner writes the redacted trace after both live protocol tests exit 0.
import assert from 'node:assert/strict'

// The two First Street vehicles draw less than the 11,500 W offered by
// the station. Check the OCPI profile independently of their AC meters.
export const EV9_AC_KW = 10.9
export const IONIQ_6_AC_KW = 11
export const INITIAL_KW = Object.freeze([138, 19.32, EV9_AC_KW, IONIQ_6_AC_KW])
export const LIMITED_KW = Object.freeze([20, 137.32, EV9_AC_KW, IONIQ_6_AC_KW])

// Transaction numbers are scoped to one station. AC-02 delivers 11 kW
// for 93 seconds before the remote stop, or 284.167 Wh to meter precision.
const receipts = new Map([
  ['E01-1-1', [3034.444, 137]], ['E01-1-2', [5000, 225]],
  ['E01-2-1', [500, 22]], ['E01-2-2', [284.167, 13]],
])

const revision = /^[0-9a-f]{40}$/

function digest(manifest, name) {
  const value = manifest.packages.find(entry => entry.file === name)?.sha256
  assert.match(value, /^[0-9a-f]{64}$/)
  return value
}

// Keep the independent suite's result. Its TAP, callbacks and credentials
// stay in the temporary consumer. A skipped case cannot count as passing.
function emspCases(tap) {
  const count = Number(tap.match(/^# tests (\d+)$/m)?.[1])
  const passed = Number(tap.match(/^# pass (\d+)$/m)?.[1])
  assert.ok(Number.isSafeInteger(count) && count === passed, 'Incomplete independent eMSP suite')
  return count
}

export function evidence(manifest, { source, browser, kit, emspTap, runs }) {
  return {
    format: 2, tested_at: new Date().toISOString(), source,
    host_sha256: digest(manifest, 'kwt-host.tar.gz'),
    game_sha256: digest(manifest, 'kwt-game-web.tar.gz'),
    browser: browser ?? null,
    csms: 'EVerest ocpp-csms',
    emsp: { name: 'ocpi-kit', version: kit, protocol: manifest.protocols.ocpi, passed: emspCases(emspTap) },
    runs,
  }
}

export function checkEvidence(manifest, report, source) {
  assert.equal(report.format, 2, 'Unknown peer evidence format')
  assert.equal(report.host_sha256, digest(manifest, 'kwt-host.tar.gz'), 'Independent peers tested a different host archive')
  assert.equal(report.game_sha256, digest(manifest, 'kwt-game-web.tar.gz'), 'Independent peers tested a different game archive')
  assert.match(report.source, revision, 'Missing source revision')
  assert.equal(report.source, source, 'Peer evidence names a different source revision')
  assert.equal(new Date(report.tested_at).toISOString(), report.tested_at, 'Missing UTC test date')
  assert.ok([null, 'chromium', 'firefox'].includes(report.browser), 'Unknown peer test environment')
  assert.equal(report.csms, 'EVerest ocpp-csms')
  assert.equal(report.emsp.name, 'ocpi-kit')
  assert.match(report.emsp.version, /^\d+\.\d+\.\d+$/)
  assert.equal(report.emsp.protocol, manifest.protocols.ocpi, 'Missing matching OCPI evidence')
  assert.ok(Number.isSafeInteger(report.emsp.passed) && report.emsp.passed >= 17, 'Missing eMSP regressions')
  assert.deepEqual(report.runs.map(run => run.version).sort(), [...manifest.protocols.ocpp].sort(),
    'Expected one independent result per OCPP version')

  // Match the independent two-site scenario. Keep only synthetic readings,
  // receipts and peer versions. Raw traffic and credentials stay private.
  for (const run of report.runs) {
    assert.match(run.csms, revision, 'Missing CSMS revision')
    assert.match(run.library, /^\d+\.\d+\.\d+$/)
    assert.equal(run.callbacks, 4, 'Missing remote callbacks')
    assert.deepEqual(run.profile_updates_w, [3500, 11500], 'Missing effective profile changes')
    // The pinned 2.0.1 peer has no ClearedChargingLimit handler. AC-01
    // clears the OCPI profile and the browser can also clear DC-01's cap.
    const stations = []
    if (run.version === 'ocpp2.0.1') {
      if (report.browser && run.call_errors.some(e => e.station === 'OCPP-E01-1-1')) stations.push('OCPP-E01-1-1')
      stations.push('OCPP-E01-2-1')
    }
    assert.deepEqual(run.call_errors, stations.map(station => ({
      station, action: 'ClearedChargingLimit', code: 'NotImplemented',
    })), 'Unexpected or unreported CSMS error')
    assert.equal(run.denied, 1, 'Missing denial')
    assert.deepEqual(run.initial, [...INITIAL_KW, 0])
    assert.deepEqual(run.limited, [...LIMITED_KW, 0])
    assert.equal(run.csms, report.runs[0].csms, 'Mixed peer revisions')
    assert.equal(run.library, report.runs[0].library, 'Mixed OCPP libraries')
    assert.equal(run.rows.length, receipts.size, 'Missing receipts')
    assert.equal(new Set(run.rows.map(row => row.uid)).size, receipts.size, 'Duplicate cabinet')
    for (const row of run.rows) {
      assert.deepEqual([row.connector, row.attempt, row.session], [1, 1, 1])
      assert.ok(row.transaction && Number.isSafeInteger(row.registers) && row.registers > 0,
        'Missing metered transaction')
      assert.deepEqual([row.wh, row.cents], receipts.get(row.uid), 'Unexpected sale on ' + row.uid)
    }
  }
  return report
}
