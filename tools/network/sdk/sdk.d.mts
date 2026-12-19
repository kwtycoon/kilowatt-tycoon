import type { GameCompany, OcpiCpo, OcppStation } from './api.mjs'
import type {
  BusinessReport, ChargerId, CommandOutcome, GameCommand, InstalledCharger, NetworkClock,
  NetworkId, OcpiConfig, OcpiRequest, OcpiResponse, OcppVersion, Operation, Scenario, SiteConfig,
} from './contract.mjs'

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
/** Apply one authorized game command. For connected players, use the session policy instead. */
export function executeGame(company: GameCompany, command: GameCommand): CommandOutcome
/** Trusted operator decisions only. Do not expose this entry point to player requests. */
export function operate(company: GameCompany, operation: Operation): CommandOutcome
export function createStation(company: GameCompany, charger: ChargerId, version: OcppVersion): OcppStation
export function createCpo(company: GameCompany, config?: OcpiConfig): OcpiCpo
export function handleOcpi(cpo: OcpiCpo, request: OcpiRequest): OcpiResponse
