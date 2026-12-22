// Installed independently with only the worker libraries in scope.
import {
  ActionKind, CommandStatus, configureScenario, createCompany, createCpo, createStation, createVen,
  executeGame, handleOcpi, Layout, OcpiMethod, OcpiModule, OcppVersion, operate, OperationKind,
  OcpiCommand, ocpiCommand, OcppAction, OcppMessageType, receiveOcpp, sendOcpp, takeOcpp,
  authorizeOcpi, bindOcpiToken, importOcpiTokens, ocpiChargingPreferences, ocpiChargingProfile,
  ocpiToken, readOcpiPage, OcpiChargingRateUnit, OcpiProfileType, OcpiTokenType, OcpiWhitelistType,
  type OcpiToken, type AttemptId,
  OCPP_MAX_STACK_LEVEL, PlayerInputKind, RackWork, RESTART_TICKS, ResetMode, readClock, readEquipment, readReport, StrategyControl, TrafficProfile,
  HostSaveState, type HostSaveReport, type CommandOutcome, type GameCommand, type Intent, type SiteConfig,
  OfflineReason, setBreaker, setMainBreaker,
} from '@kwt/host'
import { CampaignLocation, ControlRequest, LOCATION_INFO, type PollRequest, type Transition } from '@kwt/host/contract'

const location: CampaignLocation = CampaignLocation.QuickChargeExpress
const presets: readonly Layout[] = LOCATION_INFO[location].layouts
const label: string = LOCATION_INFO[CampaignLocation.CanalStreet].name
const site: SiteConfig = { site: 1, layout: Layout.Express, traffic_profile: TrafficProfile.Accelerated }
const custom: TrafficProfile = { custom: { arrivals_per_day: 325, dc_kwh: [5, 50] } }
const company = createCompany({ networkId: 'west', sites: [site, { ...site, site: 2, traffic_profile: custom }] })
const storage: HostSaveReport = { network_id: 'west', revision: 4, state: HostSaveState.Retrying }
// @ts-expect-error raw storage errors do not belong in the game
const unsafeReport: HostSaveReport = { ...storage, error: 'backend detail' }
configureScenario(company, { arrivals: [], faults: [] })
createVen(company, { program_id: 'p', ven_name: 'station', resources: { 23: 'depot' } })
// @ts-expect-error a VEN needs a program
createVen(company, { ven_name: 'station', resources: { 23: 'depot' } })
const charger = readEquipment(company)[0].id
const opened: Transition = { breaker_changed: { charger, open: true } }
// @ts-expect-error a breaker change must include the handle position
const incomplete: Transition = { breaker_changed: { charger } }
const station = createStation(company, charger, OcppVersion.V201)
const cpo = createCpo(company)
const id: string = sendOcpp(station, OcppAction.DataTransfer, { vendorId: 'KWT' })
receiveOcpp(station, [OcppMessageType.CallResult, id, { status: 'Accepted' }])
for (const frame of takeOcpp(station)) {
  if (frame[0] === OcppMessageType.Call) {
    const action: OcppAction = frame[2]
  }
}
const stop = ocpiCommand(OcpiCommand.StopSession, 'req', { session_id: 'session', response_url: 'https://example.invalid/result' })
const { items, nextOffset } = readOcpiPage(cpo, OcpiModule.Locations, { limit: 1 })
const evse = items[0].evses[0]
const owner = { country_code: 'DE', party_id: 'ABC' }
const card: OcpiToken = { ...owner, uid: 'TAG', type: OcpiTokenType.Rfid, issuer: 'Test', valid: true,
  contract_id: 'DE-ABC-01', whitelist: OcpiWhitelistType.AllowedOffline, last_updated: '2027-01-01T00:00:00Z' }
const callback = { response_url: 'https://example.invalid/result' }
const actor = { ...callback, location_id: items[0].id, evse_uid: evse.uid, token: card }
const connector = evse.connectors[0]
ocpiCommand(OcpiCommand.StartSession, 'start', { ...actor, connector_id: connector.id })
ocpiCommand(OcpiCommand.ReserveNow, 'book', { ...actor, expiry_date: '2027-01-02T00:00:00Z', reservation_id: '123' })
ocpiCommand(OcpiCommand.CancelReservation, 'cancel', { ...callback, reservation_id: '123' })
ocpiCommand(OcpiCommand.UnlockConnector, 'unlock', { ...callback, location_id: items[0].id, evse_uid: evse.uid, connector_id: connector.id })
const kwh: number = readOcpiPage(cpo, OcpiModule.Cdrs).items[0].total_energy
const imported: number = importOcpiTokens(cpo, owner, [card])
bindOcpiToken(cpo, card, 'visit')
declare const attempt: AttemptId
authorizeOcpi(cpo, attempt, { ...owner, uid: 'TEST', type: OcpiTokenType.Emaid })
ocpiToken(OcpiMethod.Put, card)
ocpiToken(OcpiMethod.Patch, card, { last_updated: card.last_updated, valid: false })
ocpiChargingPreferences('preferences', '1', { profile_type: OcpiProfileType.Fast })
ocpiChargingProfile(OcpiMethod.Put, 'set', '1', { ...callback, charging_profile: {
  charging_rate_unit: OcpiChargingRateUnit.W, charging_profile_period: [{ start_period: 0, limit: 22000 }],
} })
ocpiChargingProfile(OcpiMethod.Get, 'read', '1', { ...callback, duration: 300 })
ocpiChargingProfile(OcpiMethod.Delete, 'clear', '1', callback)
// @ts-expect-error a stop needs a session ID
ocpiCommand(OcpiCommand.StopSession, 'stop', callback)
// @ts-expect-error a reservation needs an expiry
ocpiCommand(OcpiCommand.ReserveNow, 'reserve', { ...actor, reservation_id: '123' })
// @ts-expect-error an unlock needs an explicit physical connector
ocpiCommand(OcpiCommand.UnlockConnector, 'unlock', actor)
// @ts-expect-error token patches need a timestamp
ocpiToken(OcpiMethod.Patch, card, { valid: false })
// @ts-expect-error GET needs a duration
ocpiChargingProfile(OcpiMethod.Get, 'read', '1', callback)
// @ts-expect-error unknown driver profile
ocpiChargingPreferences('pref', '1', { profile_type: 'QUICK' })
// @ts-expect-error token lists belong at the eMSP
readOcpiPage(cpo, OcpiModule.Tokens)
const response = handleOcpi(cpo, { method: OcpiMethod.Get, path: OcpiModule.Locations })
const ocpiCode: number = response.body.status_code
const timestamp: string = response.body.timestamp
// @ts-expect-error module-specific data must be checked before use
const locations: string[] = response.body.data
const command: GameCommand = {
  network_id: 'west', site: 1, installation: 0,
  action: { kind: ActionKind.Strategy, control: StrategyControl.EnergyPrice, decrease: true },
}
executeGame(company, { ...command, action: { kind: ActionKind.SetStrategy, control: StrategyControl.EnergyPrice, step: 7 } })
// @ts-expect-error direct selection requires a step
executeGame(company, { ...command, action: { kind: ActionKind.SetStrategy, control: StrategyControl.EnergyPrice } })
const rack = { kind: ActionKind.ServiceRack, outlet: 0, offer: { work: RackWork.Reset, revision: 1, max_cents: 0 } } as const
executeGame(company, { ...command, charger_id: readEquipment(company)[0]!.id, action: rack })
// @ts-expect-error a reset cannot omit the displayed rack revision
executeGame(company, { ...command, action: { ...rack, offer: { work: RackWork.Reset, max_cents: 0 } } })
const visit = { incident: 7, revision: 4, estimated_cents: 1969 }
executeGame(company, { ...command, action: { kind: ActionKind.Retry, outlet: 0, visit } })
// @ts-expect-error a return visit needs the failed order's revision
executeGame(company, { ...command, action: { kind: ActionKind.Retry, outlet: 0, visit: { incident: 7, estimated_cents: 1969 } } })
const reply: CommandOutcome = executeGame(company, command)
const result: CommandStatus = reply.status
const update: PollRequest = {
  batch: { revision: 1, requests: [
    { id: 1, intent: { command } }, { id: 2, intent: { control: ControlRequest.Release } },
  ] },
}
const maxStack: 200 = OCPP_MAX_STACK_LEVEL
const restartTicks: number = RESTART_TICKS
const powered: boolean = station.powered()
const reachable: boolean = station.reachable()
const offline: OfflineReason | undefined = station.offline_reason()
const lostPower: boolean = offline === OfflineReason.PowerOff
const tripped: CommandOutcome = setBreaker(company, charger, true)
setMainBreaker(company, charger.location, false)
operate(company, { kind: OperationKind.PowerCycle, charger, mode: ResetMode.Immediate })
executeGame(company, { ...command, charger_id: charger, action: {
  kind: ActionKind.Operate, input: { kind: PlayerInputKind.Breaker, outlet: 0, open: true },
} })
// @ts-expect-error a player cannot bypass the host to reset equipment
executeGame(company, { ...command, action: { kind: ActionKind.Operate, input: { kind: 'power_cycle', outlet: 0, mode: ResetMode.Immediate } } })
// @ts-expect-error circuit operations need an explicit target state
operate(company, { kind: OperationKind.Breaker, charger })
// @ts-expect-error a breaker needs a stable charger identity
setBreaker(company, 0, true)
// @ts-expect-error offline reasons come from the contract
const cut: boolean = station.offline_reason() === 'power_cut'
const paused = operate(company, { kind: OperationKind.Limit, charger, kw: 0 })
const tick: number = readClock(company).tick
const profit: number = readReport(company).operating_profit_cents

// Each directive must report a real type error. A permissive object or
// string silently replacing the public union will fail the package check.
// @ts-expect-error campaign properties are not installed presets
createCompany({ networkId: 'west', sites: [{ site: 1, layout: CampaignLocation.QuickChargeExpress }] })
// @ts-expect-error a location is not a host-assigned site ID
createCompany({ networkId: 'west', sites: [{ site: location, layout: Layout.Express }] })
// @ts-expect-error immutable list of installable layouts
LOCATION_INFO[location].layouts.push(Layout.FirstStreet)
// @ts-expect-error misspelled member
const typo = Layout.Expres
// @ts-expect-error wrong wire spelling
const wrong: Layout = 'express'
// @ts-expect-error site layout must be a known layout
createCompany({ networkId: 'west', sites: [{ site: 1, layout: 'unknown' }] })
// @ts-expect-error exactly one time origin
createCompany({ networkId: 'west', sites: [site], nowMs: 0, epoch: '2028-01-01T00:00:00Z' })
// @ts-expect-error custom traffic bounds are a pair
const badRange: TrafficProfile = { custom: { dc_kwh: [42] } }
// @ts-expect-error the station owns boot messages
sendOcpp(station, OcppAction.BootNotification, {})
// @ts-expect-error the CSMS originates reset commands
sendOcpp(station, OcppAction.Reset, {})
// @ts-expect-error wrong command spelling
ocpiCommand('stop_session', 'req', {})
// @ts-expect-error invalid OCPP frame
receiveOcpp(station, [OcppMessageType.CallError, 'id', 'InternalError'])
// @ts-expect-error wrong version
createStation(company, charger, 'ocpp2')
// @ts-expect-error strategy needs a control and direction
executeGame(company, { ...command, action: { kind: ActionKind.Strategy } })
// @ts-expect-error physical operations cannot be submitted by a player
const trusted: Intent = { command: { type: 'operate', network_id: 'west', operation: { kind: OperationKind.Reset, charger } } }
// @ts-expect-error local fault injection is not a game action
executeGame(company, { ...command, action: { kind: ActionKind.Operate, input: { kind: 'fault', outlet: 0 } } })
// @ts-expect-error stable charger identity required for a trusted limit
operate(company, { kind: PlayerInputKind.Limit, outlet: 0, kw: 1 })
// @ts-expect-error method comes from the OCPI wire vocabulary
handleOcpi(cpo, { method: 'get', path: OcpiModule.Locations })
// @ts-expect-error named values are immutable
OcppVersion.V16 = OcppVersion.V201
