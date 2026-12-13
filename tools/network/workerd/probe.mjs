// Test-only entry point. A local runner controls the clock and replaces the
// process. All adapter messages use simulated peers. No production routes.
import {
  ActionKind, CommandStatus, ControlRequest, createCompany, createCpo, createStation, GameCompany, handleOcpi,
  initSync, Layout, OcpiCpo, OcpiMethod, OcpiModule, OcpiStatus, OcppAction, OcppMessageType, OcppStation, OcppVersion,
  OperationKind, pollPlayer, readClock, readEquipment, receiveOcpp, release_manifest,
  StrategyControl, TICK_HZ, TrafficProfile,
} from './index.mjs'
import binary from './host.wasm'

initSync({ module: binary })
const parse = JSON.parse
const encode = JSON.stringify
const epoch = Date.parse('2027-12-31T23:59:20Z')
const layouts = [Layout.Express, Layout.Edison, Layout.FirstStreet, Layout.EightBay]
const config = layouts.map((layout, i) => ({
  site: 1 + i, layout, random_faults: false, utc_offset_seconds: [-18000, 0, 19800, 36000][i],
  seed: i ? 42 : 3, supervised: i === 0,
  arrivals_until: i ? 180 * TICK_HZ : 1,
  traffic_profile: i ? TrafficProfile.Accelerated : { custom: {
    arrivals_per_day: 86400, hourly_weights: Array(24).fill(1),
    dc_kwh: [1.5, 1.5], dc_minutes: [1, 1],
  } },
}))

function check(ok, message) {
  if (!ok) throw Error(message)
}

let company, station, cpo, log

function start(version) {
  check(typeof window === 'undefined' && typeof document === 'undefined', 'requires an isolate')
  const manifest = parse(release_manifest())
  check(manifest.protocols.ocpp.includes(version), 'unsupported version')
  company = createCompany({ networkId: 'probe', nowMs: epoch, sites: config })
  company.step(1)
  const cabinet = readEquipment(company).find(c => c.id.location === 1).id
  station = createStation(company, cabinet, version)
  station.connected()
  cpo = createCpo(company)
  log = { version, after: 0, starts: 0, ends: 0, samples: 0, callbacks: 0, pending: null }
  service()
  const locations = get(OcpiModule.Locations)
  check(locations.length === layouts.length, 'missing location')
  return {
    manifest, layouts: Object.fromEntries(parse(company.advance(0)).sites.map(s => [s.layout, s.layout_revision])),
    epoch, sites: config.map(({ site, layout, seed }) => ({ site, layout, seed })),
  }
}

function get(path) {
  const { body } = handleOcpi(cpo, { method: OcpiMethod.Get, path })
  check(body.status_code === OcpiStatus.Success, 'OCPI ' + path)
  return body.data
}

function service() {
  // Service authorizations at their original tick. No second clock in either adapter.
  for (let i = 0; i < 64; i++) {
    station.sync(company)
    const commands = parse(station.take_commands())
    const messages = station.take_outbound()
    if (!commands.length && !messages.length) {
      cpo.sync(company)
      for (const message of parse(cpo.take_outbound())) {
        cpo.receive_response(BigInt(message.id), encode({ status_code: OcpiStatus.Success }))
      }
      return
    }
    for (const { id, command } of commands) {
      check(command.network_id === 'probe' && command.operation.kind === OperationKind.Authorize, 'unexpected command')
      const outcome = company.operate(encode(command))
      check(parse(outcome).status !== CommandStatus.Rejected, 'authorization failed')
      station.command_result(BigInt(id), outcome)
    }
    for (const raw of messages) {
      const [kind, id, action, body] = parse(raw)
      if (kind === OcppMessageType.CallResult && id === 'hold' && action.status === 'UnknownVendorId') {
        log.callbacks++
        continue
      }
      check(kind === OcppMessageType.Call, 'unexpected reply ' + raw)
      const reply = {}
      if (action === OcppAction.BootNotification || action === OcppAction.Heartbeat) {
        reply.currentTime = readClock(company).utc
        if (action === OcppAction.BootNotification) Object.assign(reply, { status: 'Accepted', interval: 30 })
      }
      if (action === OcppAction.Authorize) {
        reply[log.version === OcppVersion.V16 ? 'idTagInfo' : 'idTokenInfo'] = { status: 'Accepted' }
      }
      if (action === OcppAction.StartTransaction) Object.assign(reply, { transactionId: 73, idTagInfo: { status: 'Accepted' } })
      if (action === OcppAction.StartTransaction || body.eventType === 'Started') {
        log.starts++
        log.transaction = body.transactionInfo?.transactionId ?? reply.transactionId
      }
      if (action === OcppAction.MeterValues || body.triggerReason === 'MeterValuePeriodic') log.samples++
      if (action === OcppAction.StopTransaction || body.eventType === 'Ended') {
        check((body.transactionInfo?.transactionId ?? body.transactionId) === log.transaction, 'transaction changed')
        log.ends++
      }
      receiveOcpp(station, [OcppMessageType.CallResult, id, reply])
    }
  }
  throw Error('OCPP did not settle')
}

function wake(ms) {
  const now = epoch + ms
  const due = company.ticks_due(now)
  const budget = Number(due > 30n ? 30n : due)
  for (let i = 0; i < budget; i++) {
    company.step(1)
    service()
  }
  const { clock, event_cursor, transitions, sites, delivered_wh, cash_cents } =
    parse(company.snapshot_since(BigInt(log.after)))
  check(transitions.after === log.after && transitions.through === event_cursor, 'cursor discontinuity')
  log.after = event_cursor
  check(Date.parse(clock.utc) === epoch + Math.floor(clock.tick * 1000 / TICK_HZ), 'UTC drift')
  const meter = sites[0].outlets[0]
  if (clock.tick === 40 * TICK_HZ) {
    check(clock.utc_day === 2 && meter.contact != null && meter.kw > 0, 'inactive at UTC midnight')
    check(log.starts === 1 && log.ends === 0, 'transaction did not cross UTC midnight')
    log.midnightWh = meter.wh
  }
  return {
    clock, transitions, delivered_wh, cash_cents, meter: {
      contact: meter.contact, wh: meter.wh, receipts: meter.receipts, kw: meter.kw,
    }, starts: log.starts, ends: log.ends, transaction: log.transaction,
  }
}

// A tab requests the grant during a live charge. Give the original
// controller a lost handoff reply and an invalidated command in one batch.
function handoff() {
  const { tick, utc } = readClock(company)
  return pollPlayer(company, 'first', Date.parse(utc), {
    tick, cursor: log.after, batch: { revision: 2, requests: [
      { id: 1, intent: { control: ControlRequest.Handoff } },
      { id: 2, intent: { command: {
        network_id: 'probe', site: 1, installation: 0,
        action: { kind: ActionKind.Strategy, control: StrategyControl.EnergyPrice, decrease: false },
      } } },
    ] },
  })
}

function save() {
  const now = Date.parse(readClock(company).utc)
  company.join_player('first', now)
  company.join_player('second', now)
  const waiting = pollPlayer(company, 'second', now, {
    batch: { revision: 1, requests: [{ id: 1, intent: { control: ControlRequest.Request } }] },
  })
  check(waiting.control.waiting && waiting.control.revision === 2, 'missing request for control')
  const reply = handoff()
  check(!reply.control.yours && reply.control.revision === 3, 'handoff failed')
  check(reply.replies.length === 1 && reply.replies[0].outcome.status === CommandStatus.Rejected, 'stale write')
  log.handoff = reply

  // An operation for the host is pending at the same boundary as the charge.
  station.receive(encode([2, 'hold', 'DataTransfer', { vendorId: 'Probe' }]))
  const calls = station.take_host_requests()
  check(calls.length === 1 && parse(calls[0])[1] === 'hold', 'missing host request')
  log.pending = calls[0]
  return checkpoint()
}

// Measuring an idle checkpoint must not repeat the handoff or the host request.
function checkpoint() {
  return {
    company: company.checkpoint(), ocpp: station.checkpoint(company),
    ocpi: cpo.checkpoint(company), players: company.player_state(), log,
  }
}

function resume(saved) {
  if (saved) {
    company = GameCompany.restore(saved.company)
    company.restore_players(saved.players)
    station = OcppStation.restore(company, saved.ocpp)
    cpo = OcpiCpo.restore(company, saved.ocpi)
    log = saved.log
  }
  check(encode(handoff()) === encode(log.handoff), 'lost or duplicated player outcome')
  const owner = pollPlayer(company, 'second', Date.parse(readClock(company).utc))
  check(owner.control.yours && owner.replies.length === 0, 'wrong player or leaked reply')
  const [, id, action] = parse(log.pending)
  check(parse(station.pending_host_requests())[id] === action, 'wrong outstanding request')
  station.host_reply(id, '{"status":"UnknownVendorId"}')
  log.pending = null
  service()
  check(log.callbacks === 1, 'missing or duplicate host reply')
  return readClock(company)
}

function finish() {
  const { clock, cash_cents, delivered_wh, sites } = parse(company.advance(0))
  const receipts = sites.map(s => s.outlets.reduce((sum, o) => sum + o.receipts, 0))
  const cdrs = get('cdrs')
  check(log.midnightWh > 0 && receipts[0] === 1, 'missing midnight charge or settlement')
  check(log.starts === 1 && log.ends === 1 && log.callbacks === 1, 'unexpected transaction count')
  check(cdrs.length === receipts.reduce((a, b) => a + b, 0), 'CDR count')
  return { clock, log, receipts, cash_cents, delivered_wh, cdrs, report: parse(company.business_report()) }
}

export default {
  async fetch(request) {
    try {
      if (request.method !== 'POST') return new Response(null, { status: 405 })
      const { op, arg } = await request.json()
      const result = { start, wake, checkpoint, save, resume, finish }[op](arg)
      return Response.json(result)
    } catch (error) {
      return new Response(String(error) + '\n' + (error.stack ?? ''), { status: 500 })
    }
  },
}
