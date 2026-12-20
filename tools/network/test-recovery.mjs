import assert from 'node:assert/strict'
import { test } from 'node:test'
import { OcpiCpo, OcppStation, ProtocolGroup } from '@kwt/host/node'
import { Visit, callback, starts, ends, longVisit, versions } from './protocol-fixture.mjs'

function reconcile(r, frame) {
  const [kind, id] = frame
  assert.equal(kind, 2)
  assert.deepEqual(JSON.parse(r.station.in_flight()), frame)
  assert.deepEqual(r.station.take_outbound(), [], 'ambiguous call automatically retried')
  assert.throws(() => r.station.receive(JSON.stringify([3, 'wrong-' + id, {}])), /mismatched/)
  assert.deepEqual(JSON.parse(r.station.in_flight()), frame)
  r.reply(frame)
  assert.throws(() => r.reply(frame), /unsolicited|mismatched/)
}

for (const version of versions) {
  test(version + ' meters a single OCPI-authorized visit after handoff and restore', t => {
    const r = new Visit(t, version, { admission: 'ocpi' })
    r.until(() => r.outlet.awaiting_admission)
    const [site] = r.data('locations')
    const token = { type: 'APP_USER', uid: 'PHONE', country_code: 'DE', party_id: 'ABC',
      contract_id: 'DE-ABC-000000001', issuer: 'Test', valid: true, whitelist: 'NEVER',
      last_updated: r.clock.utc }
    const op = { method: 'POST', request_id: 'app-start', body: { response_url: callback,
      token, location_id: site.id, evse_uid: site.evses[0].uid, authorization_reference: 'phone-1' } }
    assert.equal(r.request('commands/START_SESSION', op).body.data.result, 'ACCEPTED')
    const [pending] = r.group.take(r.cpo)
    const result = r.group.execute(r.cpo, pending.id, true)
    assert.notEqual(result.status, 'rejected')
    r.restore()
    assert.deepEqual(r.group.take(r.cpo)[0].outcome, result)
    r.group.complete(r.cpo, pending.id)
    r.until(() => r.outlet.wh > 0)
    const [active] = r.data('sessions')
    assert.equal(active.cdr_token.uid, token.uid)
    assert.equal(active.auth_method, 'COMMAND')
    assert.equal(active.authorization_reference, 'phone-1')
    assert.equal(r.request('commands/START_SESSION', op).body.data.result, 'ACCEPTED')
    assert.deepEqual(r.group.take(r.cpo), [])
    assert.equal(r.request('commands/STOP_SESSION', stop(r)).body.data.result, 'ACCEPTED')
    r.until(() => !r.outlet.contact)
    assert.equal(r.messages.filter(f => f[2] === 'Authorize').length, 0)
    assert.equal(r.messages.filter(starts).length, 1)
    assert.equal(r.messages.filter(ends).length, 1)
    const deliveries = JSON.parse(r.cpo.take_outbound())
    assert.ok(!deliveries.some(m => m.path.startsWith('tokens/')))
    assert.deepEqual(deliveries.filter(m => m.path === callback).map(m => m.body.result), ['ACCEPTED', 'ACCEPTED'])
    const [bill] = r.data('cdrs')
    assert.equal(bill.session_id, active.id)
    assert.equal(bill.authorization_reference, 'phone-1')
    assert.ok(Math.abs(bill.total_energy * 1000 - r.outlet.wh) < 0.001)
    assert.equal(r.outlet.receipts, 1)
  })

  for (const boundary of ['authorize', 'start']) {
    test(version + ' late ' + boundary + ' cannot energize a replacement driver', t => {
      const r = new Visit(t, version, { arrivals_until: 1800 })
      const call = r.hold(boundary === 'start' ? starts : frame => frame[2] === 'Authorize')
      const first = r.outlet.contact
      const initial = r.group.checkpoint()
      r.restore(initial, false)
      r.step(299)
      assert.equal(r.outlet.awaiting_admission, true)
      assert.equal(r.outlet.wh, 0)
      r.restore(undefined, false)
      r.step(1)
      assert.equal(r.outlet.awaiting_admission, false)
      r.until(() => r.outlet.awaiting_admission && r.outlet.contact.visit !== first.visit)
      const next = r.outlet.contact
      assert.notDeepEqual(next.attempt, first.attempt)
      r.restore()
      reconcile(r, call)
      assert.deepEqual(r.group.take(r.station), [])
      const second = r.hold(frame => frame[2] === 'Authorize')
      assert.notEqual(second[1], call[1])
      assert.equal(r.outlet.awaiting_admission, true)
      assert.deepEqual(r.outlet.contact, next)
      // Refuse the second authorization separately and drain the old close.
      const deny = { status: 'Blocked' }
      r.station.receive(JSON.stringify([3, second[1], r.modern ? { idTokenInfo: deny } : { idTagInfo: deny }]))
      r.until(() => !r.outlet.contact)
      const closes = r.messages.filter(ends)
      assert.equal(closes.length, boundary === 'start' ? 1 : 0)
      if (closes.length) {
        const body = closes[0][3]
        assert.equal(body.transactionInfo?.transactionId ?? body.transactionId, r.transaction)
        assert.equal(r.modern ? body.meterValue[0].sampledValue[0].value : body.meterStop, 0)
      }
      assert.equal(r.outlet.receipts, 0)
      assert.equal(r.outlet.wh, 0)
      assert.deepEqual(r.data('cdrs'), [])
    })
  }

  test(version + ' drops an unsent start after the contact expires offline', t => {
    const r = new Visit(t, version)
    const auth = r.hold(frame => frame[2] === 'Authorize')
    r.reply(auth)
    // Lose the socket before take_outbound hands off the new start.
    r.station.disconnected()
    r.restore(undefined, false)
    r.until(() => !r.outlet.contact)
    assert.equal(r.station.in_flight(), undefined)
    r.restore()
    r.pump()
    assert.deepEqual(r.messages.filter(frame => starts(frame) || ends(frame)), [])
    assert.equal(r.outlet.wh, 0)
    assert.deepEqual(r.data('cdrs'), [])
  })

  test(version + ' resolves a lost start, expires an offline limit and reconciles a lost stop', t => {
    const r = new Visit(t, version)
    r.pump()
    r.profile(22, 8)
    const call = r.hold(starts)
    r.station.disconnected()
    r.step(45)
    assert.equal(r.outlet.wh, 0)
    r.restore()
    reconcile(r, call)
    r.until(() => r.outlet.wh > 0)
    assert.equal(r.outlet.kw, 22)
    const { session } = r.outlet.contact
    r.station.disconnected()
    r.step(90)
    assert.equal(r.outlet.kw, 22)
    const earlier = r.outlet.wh
    r.restore(undefined, false)
    r.step(180)
    assert.equal(r.outlet.limit, null)
    assert.ok(r.outlet.kw > 22 && r.outlet.wh > earlier)
    assert.deepEqual(r.outlet.contact.session, session)
    r.restore()
    r.pump()
    const action = r.modern ? 'RequestStopTransaction' : 'RemoteStopTransaction'
    assert.equal(r.call('remote', action, { transactionId: r.transaction }).status, 'Accepted')
    const end = r.hold(ends)
    assert.equal(r.outlet.receipts, 1)
    const bills = r.data('cdrs')
    assert.equal(bills.length, 1)
    r.restore()
    reconcile(r, end)
    r.until(() => !r.outlet.contact)
    assert.equal(r.outlet.receipts, 1)
    assert.deepEqual(r.data('cdrs'), bills)
    assert.equal(r.messages.filter(starts).length, 1)
    assert.equal(r.messages.filter(ends).length, 1)
    const readings = r.messages.filter(([, , a, b]) => a === 'MeterValues' || b.eventType === 'Updated')
    assert.ok(readings.length >= 8)
    let time = 0, meter = 0
    for (const [, , , value] of readings) {
      assert.equal(value.transactionInfo?.transactionId ?? value.transactionId, r.transaction)
      const [{ timestamp, sampledValue }] = value.meterValue
      assert.ok(Date.parse(timestamp) > time)
      assert.ok(Number(sampledValue[0].value) >= meter)
      time = Date.parse(timestamp)
      meter = Number(sampledValue[0].value)
    }
    if (r.modern) {
      const seq = r.messages.filter(m => m[2] === 'TransactionEvent').map(m => m[3].seqNo)
      assert.deepEqual(seq, seq.map((_, i) => i))
    }
  })
}

const ack = JSON.stringify({ status_code: 1000 })

function stop(r) {
  const [session] = r.data('sessions')
  return { method: 'POST', request_id: 'stop', body: { session_id: session.id, response_url: callback } }
}

test('OCPI resumes handoff, physical stop and separate callback and CDR deliveries', t => {
  const r = new Visit(t, versions[1])
  r.until(() => r.outlet.wh > 0)
  const path = 'commands/STOP_SESSION'
  const op = stop(r)
  const accepted = r.request(path, op)
  assert.equal(accepted.body.data.result, 'ACCEPTED')
  const [pending] = r.group.take(r.cpo)
  assert.equal(r.outlet.charging, true)
  assert.deepEqual(r.data('cdrs'), [])
  assert.throws(() => r.group.complete(r.cpo, pending.id), /Missing command outcome/)
  assert.throws(() => r.cpo.command_result(999n, '{}'))
  r.restore()
  assert.deepEqual(r.request(path, op), accepted)
  assert.equal(r.request(path, { ...op, body: { ...op.body, session_id: 'other' } }).status, 409)
  assert.deepEqual(r.group.take(r.cpo), [pending])

  // Application annotations must never become commands or stored decisions.
  const [inspection] = r.group.take(r.cpo)
  inspection.command.operation.kind = 'reset'
  inspection.outcome = { status: 'rejected' }
  assert.deepEqual(r.group.take(r.cpo), [pending])
  const result = r.group.execute(r.cpo, pending.id, true)
  assert.equal(result.status, 'pending')
  const [reply] = r.group.take(r.cpo)
  assert.deepEqual(reply.outcome, result)
  reply.outcome.status = 'rejected'
  assert.deepEqual(r.group.execute(r.cpo, pending.id, true), result)
  r.restore()
  const before = r.company.checkpoint()
  assert.deepEqual(r.group.execute(r.cpo, pending.id, true), result)
  assert.equal(r.company.checkpoint(), before)
  r.group.complete(r.cpo, pending.id)
  assert.throws(() => r.cpo.command_result(BigInt(pending.id), JSON.stringify(result)), /unknown/)
  r.restore()
  assert.ok(!JSON.parse(r.cpo.take_outbound()).some(m => m.path === callback || m.path === 'cdrs'))
  r.step(1)
  assert.equal(r.outlet.receipts, 1)
  const sent = JSON.parse(r.cpo.take_outbound())
  const bills = sent.filter(m => m.path === 'cdrs')
  const callbacks = sent.filter(m => m.path === callback)
  assert.equal(bills.length, 1)
  assert.deepEqual(callbacks.map(m => m.body.result), ['ACCEPTED'])
  const [charge] = bills
  const [notice] = callbacks
  assert.deepEqual(r.data('cdrs'), [charge.body])
  assert.equal(charge.body.session_id, op.body.session_id)
  r.restore()
  assert.deepEqual(JSON.parse(r.cpo.take_outbound()), [])
  const outstanding = JSON.parse(r.cpo.in_flight())
  assert.ok(outstanding.some(m => m.id === charge.id))
  assert.ok(outstanding.some(m => m.id === notice.id))
  assert.throws(() => r.cpo.receive_response(BigInt(charge.id), '{"status_code":2001}'), /acknowledge/)
  // The peer already has the CDR. It confirms the earlier receipt. Only
  // the callback was missing and needs a deliberate retry by its original ID.
  const notify = BigInt(notice.id)
  r.cpo.retry(notify)
  assert.throws(() => r.cpo.receive_response(notify, ack), /unknown/)
  assert.deepEqual(JSON.parse(r.cpo.take_outbound()), [notice])
  r.cpo.receive_response(notify, ack)
  r.restore()
  assert.throws(() => r.cpo.receive_response(notify, ack), /unknown/)
  for (const { id } of outstanding.reverse()) if (id !== notice.id) r.cpo.receive_response(BigInt(id), ack)
  assert.deepEqual(JSON.parse(r.cpo.in_flight()), [])
  assert.throws(() => r.cpo.retry(BigInt(charge.id)), /unknown/)
  assert.deepEqual(r.request(path, op), accepted)
  assert.equal(r.request(path, { ...op, request_id: 'late' }).body.data.result, 'UNKNOWN_SESSION')
  assert.deepEqual(r.group.take(r.cpo), [])
  r.until(() => !r.outlet.contact)
  assert.equal(r.outlet.receipts, 1)
  assert.deepEqual(r.data('cdrs'), [charge.body])
  assert.ok(!JSON.parse(r.cpo.take_outbound()).some(m => m.path === callback || m.path === 'cdrs'))
})

test('OCPI immediate acceptance can end in a denial or timeout with no physical stop', t => {
  for (const denied of [true, false]) {
    const r = new Visit(t, versions[0], longVisit)
    r.until(() => r.outlet.wh > 0)
    const operation = stop(r)
    const response = r.request('commands/STOP_SESSION', operation)
    const { timeout, result } = response.body.data
    assert.equal(result, 'ACCEPTED')
    const [{ id }] = r.group.take(r.cpo)
    const start = r.outlet.wh
    r.restore()
    if (denied) {
      r.group.execute(r.cpo, id, false)
      r.group.complete(r.cpo, id)
    } else {
      // Continue the physical clock while the host is deciding.
      for (let second = 0; second < timeout; second++) {
        r.company.step(30)
        r.group.sync()
      }
    }
    r.restore()
    assert.throws(() => r.group.execute(r.cpo, id, true), /expired/)
    assert.deepEqual(r.request('commands/STOP_SESSION', operation), response)
    r.step(2)
    const callbacks = JSON.parse(r.cpo.take_outbound()).filter(m => m.path === callback)
    assert.deepEqual(callbacks.map(m => m.body.result), [denied ? 'REJECTED' : 'TIMEOUT'])
    assert.ok(r.outlet.wh > start)
    assert.equal(r.outlet.charging, true)
    assert.equal(r.outlet.receipts, 0)
    assert.deepEqual(r.data('cdrs'), [])
  }
})

test('a gap requires the matching group and replay, never a partial adapter restore', t => {
  const r = new Visit(t, versions[1], longVisit)
  r.until(() => r.outlet.wh > 0)
  const saved = r.group.checkpoint()
  const { body, sha256 } = JSON.parse(saved)
  assert.throws(() => ProtocolGroup.restore(JSON.stringify({ body: body + ' ', sha256 })), /Inconsistent/)
  const station = r.station.checkpoint(r.company)
  const cpo = r.cpo.checkpoint(r.company)
  const cursor = r.frame.event_cursor
  // Let a subscriber fall more than one complete history window behind.
  for (let i = 0; i < 140; i++) r.company.step(30)
  assert.throws(() => r.company.events_since(BigInt(cursor)), /outside retained range/)
  assert.throws(() => r.cpo.sync(r.company), /outside retained range/)
  assert.throws(() => r.station.sync(r.company), /outside retained range/)
  assert.throws(() => OcpiCpo.restore(r.company, cpo), /event cursor/)
  assert.throws(() => OcppStation.restore(r.company, station), /event cursor/)
  assert.throws(() => r.group.checkpoint(), /outside retained range/)
  const expected = r.frame
  const report = r.company.business_report()
  r.restore(saved)
  r.step(140 * 30)
  assert.deepEqual(r.frame, expected)
  assert.equal(r.company.business_report(), report)
  r.restore()
  assert.equal(JSON.parse(r.cpo.meter(r.data('sessions')[0].id)).meter_wh, r.outlet.wh)
})
