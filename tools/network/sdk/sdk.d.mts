import type { GameCompany, OcpiCpo, OcppStation } from './api.mjs'
import type {
  BusinessReport, ChargerId, CommandOutcome, GameCommand, InstalledCharger, NetworkClock,
  NetworkId, OcpiCommand, OcpiConfig, OcpiRequest, OcpiResponse, OcppAction, OcppHostAction,
  OcppMessageType, OcppVersion, Operation, PollRequest, PollResponse, Scenario, SiteConfig,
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
/** Apply a tab's grant, retry policy and optional batch in the shared player session. */
export function pollPlayer(company: GameCompany, token: string, nowMs: number, request?: PollRequest): PollResponse
/** Apply one authorized game command. For connected players, use the session policy instead. */
export function executeGame(company: GameCompany, command: GameCommand): CommandOutcome
/** Trusted operator decisions only. Do not expose this entry point to player requests. */
export function operate(company: GameCompany, operation: Operation): CommandOutcome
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
export function ocpiCommand(action: OcpiCommand, requestId: string, body: Record<string, unknown>): OcpiRequest
export function handleOcpi(cpo: OcpiCpo, request: OcpiRequest): OcpiResponse
