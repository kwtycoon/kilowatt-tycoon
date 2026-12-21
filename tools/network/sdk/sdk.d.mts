import type { GameCompany, OcpiCpo, OcppStation, OpenAdrVen } from './api.mjs'
import type {
  ActiveFault, FaultEntry, ResetMode,
  Arrival, ArrivalRefusal, BusinessReport, ChargerId, CommandOutcome, DispatchedArrival, FaultRefusal, GameCommand, InstalledCharger, NetworkClock,
  NetworkId, OcpiCommand, OcpiConfig, OcpiRequest, OcpiResponse, OcppAction, OcppHostAction,
  AttemptId, OcpiCdr, OcpiChargingPreferences, OcpiChargingProfile, OcpiLocation, OcpiMethod,
  OcpiModule, OcpiQuery, OcpiSession, OcpiStartSession, OcpiTariff, OcpiToken, OcpiTokenIdentity,
  OcppMessageType, OcppVersion, Operation, PollRequest, PollResponse, RepairRefusal, ReturnVisit, Scenario, ScheduledFault,
  SiteConfig, SiteId, VehicleSpec,
} from './contract.mjs'

export const HostSaveState: Readonly<{ Failed: 'failed', Retrying: 'retrying', Stored: 'stored' }>
/** Set Stored only once the application has durably committed its private record. */
export type HostSaveReport = {
  network_id: NetworkId
  revision: number
  state: typeof HostSaveState[keyof typeof HostSaveState]
}

export type CompanyOptions = {
  networkId: NetworkId
  sites: readonly SiteConfig[]
} & (
  | { nowMs?: number, epoch?: never }
  | { epoch: string, nowMs?: never }
)

/** Live by default, or supply an ISO UTC epoch for a repeatable simulation. Free once when finished. */
export function createCompany(options: CompanyOptions): GameCompany
export function readEquipment(company: GameCompany): InstalledCharger[]
export function readClock(company: GameCompany): NetworkClock
export function readReport(company: GameCompany): BusinessReport
export function configureScenario(company: GameCompany, scenario: Scenario): void
/** Every vehicle model KWT simulates, with the connectors it takes and the stops its drivers make. */
export function readVehicleCatalog(): VehicleSpec[]
/** Every fault kind: what it stops, how it clears and how OCPP reports it. Needs no company. */
export function readFaultCatalog(): FaultEntry[]
/** Every charger with a fault now, without advancing the company. */
export function readFaults(company: GameCompany): ActiveFault[]
export type DriverOutcome = CommandOutcome & {
  reason: ArrivalRefusal | null
  /** Present once applied: the driver KWT sends, with every choice made. */
  arrival?: DispatchedArrival | null
}
/**
 * Trusted hosts only. The car drives in during the step that ends at `arrival.tick`.
 * Leave out `vehicle`, `model`, `energy_kwh` or `patience` to let KWT choose, and
 * give `connector` to ask for a car that takes it.
 */
export function dispatchDriver(company: GameCompany, arrival: Arrival): DriverOutcome
export type FaultOutcome = CommandOutcome & { reason: FaultRefusal | null }
/** Trusted hosts only. The fault happens in the step that ends at `fault.tick`, as a normal fault of its type. */
export function injectFault(company: GameCompany, fault: ScheduledFault): FaultOutcome
/** `[from, to]` in network ticks: the technician arrives no earlier than `from` and no later than `to`. */
export type VisitWindow = readonly [from: number, to: number]
export type TechnicianDispatch = {
  charger: ChargerId
  /** From the same `readFaults` entry as the charger. */
  incident: number
  /** 0 to 255. A larger priority goes first. Defaults to 1. Rebooking keeps the original priority. */
  priority?: number
  /** Defaults to from now until a day from now. */
  window?: VisitWindow
}
export type RepairOutcome = CommandOutcome & { reason: RepairRefusal | null }
/**
 * Trusted hosts only. Book the network technician for an open incident, within the next day or
 * in `window`. After a failed visit this is refused with `needs_approval`: use `approveReturnVisit`.
 */
export function dispatchTechnician(company: GameCompany, dispatch: TechnicianDispatch): RepairOutcome
export type ReturnVisitApproval = {
  charger: ChargerId
  /** Pass the exact entry shown from the site's `property.return_visits`.
   * A changed revision or estimate is refused with `RepairRefusal.VisitChanged`. */
  visit: ReturnVisit
  /** Defaults to from now until a day from now. */
  window?: VisitWindow
}
/** Trusted hosts only. The player's "send again" after a failed repair, at the listed estimate. */
export function approveReturnVisit(company: GameCompany, approval: ReturnVisitApproval): RepairOutcome
/**
 * Trusted hosts only. With no mode this is the player's restart: soft, or hard where the
 * fault needs it. A `ResetMode` power cycles the controller in that mode.
 */
export function restartCharger(company: GameCompany, charger: ChargerId, mode?: ResetMode): CommandOutcome
/** Apply a tab's grant, retry policy and optional batch in the shared player session. */
export function pollPlayer(company: GameCompany, token: string, nowMs: number, request?: PollRequest): PollResponse
/** Apply one authorized game command. For connected players, use the session policy instead. */
export function executeGame(company: GameCompany, command: GameCommand): CommandOutcome
/** Trusted operator decisions only. Do not expose this entry point to player requests. */
export function operate(company: GameCompany, operation: Operation): CommandOutcome
/** Open (`true`) or close (`false`) one charger's breaker. Trusted hosts only. */
export function setBreaker(company: GameCompany, charger: ChargerId, open: boolean): CommandOutcome
/** Open (`true`) or close (`false`) a location's main breaker. Trusted hosts only. */
export function setMainBreaker(company: GameCompany, location: SiteId, open: boolean): CommandOutcome
export function createStation(company: GameCompany, charger: ChargerId, version: OcppVersion): OcppStation

export type OcppFrame =
  | readonly [typeof OcppMessageType.Call, string, OcppAction, Record<string, unknown>]
  | readonly [typeof OcppMessageType.CallResult, string, Record<string, unknown>]
  | readonly [typeof OcppMessageType.CallError, string, string, string, Record<string, unknown>]

/** Originate a host-managed call. The negotiated version validates the action and body. */
export function sendOcpp(station: OcppStation, action: OcppHostAction, payload: Record<string, unknown>): string
export function receiveOcpp(station: OcppStation, frame: OcppFrame): void
export function takeOcpp(station: OcppStation): OcppFrame[]

export function createCpo(company: GameCompany, config?: OcpiConfig): OcpiCpo

export interface OpenAdrConfig {
  program_id: string
  ven_name: string
  /** The OpenADR resource name of each site that takes part. */
  resources: Record<number, string>
  report_seconds?: number
}
export function createVen(company: GameCompany, config: OpenAdrConfig): OpenAdrVen
type Callback = { response_url: string }
export type OcpiCommandBody = {
  [OcpiCommand.StartSession]: OcpiStartSession
  [OcpiCommand.StopSession]: Callback & { session_id: string }
  [OcpiCommand.UnlockConnector]: Callback & { location_id: string, evse_uid: string, connector_id: string }
  [OcpiCommand.ReserveNow]: Callback & {
    token: OcpiToken, location_id: string, evse_uid?: string, reservation_id: string,
    expiry_date: string, authorization_reference?: string
  }
  [OcpiCommand.CancelReservation]: Callback & { reservation_id: string }
}
export function ocpiCommand<C extends OcpiCommand>(action: C, requestId: string, body: OcpiCommandBody[C]): OcpiRequest
export function handleOcpi(cpo: OcpiCpo, request: OcpiRequest): OcpiResponse

type Collections = {
  [OcpiModule.Locations]: OcpiLocation
  [OcpiModule.Tariffs]: OcpiTariff
  [OcpiModule.Sessions]: OcpiSession
  [OcpiModule.Cdrs]: OcpiCdr
}
/** Read one page locally. A null nextOffset marks the end. */
export function readOcpiPage<M extends keyof Collections>(cpo: OcpiCpo, module: M,
  query?: Pick<OcpiQuery, 'offset' | 'limit' | 'date_from' | 'date_to'>):
  { items: Collections[M][], total: number, limit: number, nextOffset: number | null }

export function ocpiToken(method: typeof OcpiMethod.Get, token: OcpiTokenIdentity): OcpiRequest
export function ocpiToken(method: typeof OcpiMethod.Put, token: OcpiToken): OcpiRequest
export function ocpiToken(method: typeof OcpiMethod.Patch, token: OcpiTokenIdentity,
  patch: Partial<OcpiToken> & { last_updated: string }): OcpiRequest
export function ocpiChargingPreferences(requestId: string, sessionId: string, body: OcpiChargingPreferences): OcpiRequest
export function ocpiChargingProfile(method: typeof OcpiMethod.Put, requestId: string, sessionId: string,
  body: Callback & { charging_profile: OcpiChargingProfile }): OcpiRequest
export function ocpiChargingProfile(method: typeof OcpiMethod.Get, requestId: string, sessionId: string,
  query: Callback & { duration: number }): OcpiRequest
export function ocpiChargingProfile(method: typeof OcpiMethod.Delete, requestId: string, sessionId: string,
  query: Callback): OcpiRequest

/** Merge an authenticated GET page, returning the number of new or newer records. */
export function importOcpiTokens(cpo: OcpiCpo, owner: Pick<OcpiTokenIdentity, 'country_code' | 'party_id'>,
  page: readonly OcpiToken[]): number
/** Pass null to drop the association. */
export function bindOcpiToken(cpo: OcpiCpo, token: OcpiTokenIdentity, visit: string | null): void
export function authorizeOcpi(cpo: OcpiCpo, attempt: AttemptId, token: OcpiTokenIdentity): void
