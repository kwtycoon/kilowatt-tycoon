import type { GameCompany, OcppStation, OcpiCpo, OpenAdrVen } from '../api.mjs'
export { GameCompany, OcppStation, OcpiCpo, OpenAdrVen, release_manifest } from '../api.mjs'

import type { Server } from 'node:http'
import type {
  CommandOutcome, OcpiConfig, OcpiOutbound, OcpiResponse, OcpiVersion, OcppVersion, Operation,
  PollRequest, PollResponse, SiteConfig,
} from '../contract.mjs'
import type { CompanyOptions, OpenAdrConfig } from '../sdk.mjs'
export * from '../contract.mjs'
export * from '../sdk.mjs'

import type { Compatibility, PlayerHost } from './serve.mjs'
export { serve } from './serve.mjs'
export type { Compatibility, PlayerHost } from './serve.mjs'

/** A player session layer borrowing one company. Player state contains private tokens. */
export class Host implements PlayerHost {
  constructor(company: GameCompany, playerState?: string)
  static live(options: CompanyOptions): Host
  static demo(now: number): Host
  static restore(record: string): Host
  readonly company: GameCompany
  readonly network: string
  compatibility(): Compatibility
  playerState(): string
  checkpoint(): string
  wake(now: number): void
  join(now: number): string
  leave(token: string): void
  poll(token: string, now: number, request: PollRequest): PollResponse
}

type Adapter = OcppStation | OcpiCpo | OpenAdrVen

/** Owns the company and all its adapters. Free the group once when finished. */
export class ProtocolGroup {
  constructor(company: GameCompany, stations: readonly OcppStation[], cpo: OcpiCpo, ven?: OpenAdrVen)
  /** Omit ocpp for roaming only. With both protocols, select the admission authority. */
  static attach(company: GameCompany, options:
    | { ocpp: OcppVersion, ocpi?: OcpiConfig, openadr?: OpenAdrConfig, admission?: 'ocpp' | 'ocpi' }
    | { ocpp?: undefined, ocpi: OcpiConfig, openadr?: OpenAdrConfig, admission?: 'ocpi' }): ProtocolGroup
  static restore(saved: string): { group: ProtocolGroup, privateState?: unknown }
  readonly company: GameCompany
  readonly stations: readonly OcppStation[]
  readonly cpo: OcpiCpo
  readonly ven?: OpenAdrVen
  readonly endpoints: readonly Adapter[]
  sync(): void
  /** Inspect private copies. Executing the ID uses the original, immutable decision input. */
  take(adapter: Adapter): Array<{
    id: number
    command: { type: 'operate', network_id: string, operation: Operation }
    outcome?: CommandOutcome
  }>
  execute(adapter: Adapter, id: number, allowed: boolean): CommandOutcome
  complete(adapter: Adapter, id: number): void
  checkpoint(privateState?: unknown): string
  free(): void
}

/** A live network with sockets to a CSMS and requests to an OpenADR VTN. */
export class Online extends Host {
  readonly group: ProtocolGroup
  /** The charger's identity at the CSMS. */
  name(station: OcppStation): string
  /** Keep the saved file private. It contains player tokens. */
  save(file: string): void
  close(): Promise<void>
}
export interface Peer {
  url: string
  token?: string
}
export interface OnlineOptions {
  sites: readonly SiteConfig[]
  /** Three capital letters or digits. */
  code: string
  version?: OcppVersion
  csms?: Peer
  vtn?: Peer
  /** The VTN program that can limit the sites. */
  program?: string
  /** The public HTTPS address of the OCPI endpoint, for links between pages. */
  ocpiUrl?: string
  now?: number
  log?(protocol: string, endpoint: string, direction: string, message: string): void
}
/** Check a peer's URL. It must use TLS, or stay on this machine. */
export function peerUrl(text: string, scheme: 'ws' | 'http'): string
/** Open the network saved in the file, or a new one. */
export function openNetwork(options: OnlineOptions, file?: string): Online
/** A read-only OCPI endpoint on loopback. */
export function serveOcpi(host: Online, options: { token: string, port?: number }): Promise<Server>

export interface Assignment {
  network: string
  code: string
  csms: string
  emsp: string
  callbacks: string[]
}
export interface Route {
  readonly network: string
  readonly peer: string
  readonly endpoint: string
  readonly protocol: OcppVersion | OcpiVersion
}
export interface Delivery {
  endpoint: string
  message: OcpiOutbound
}

/** Bind trusted transport identities to adapters before accepting messages. */
export class ProtocolRoutes {
  constructor(assignments: Assignment[])
  /** Throws while a charger has no power or no radio link. */
  open(network: string, peer: string, endpoint: string, adapter: Adapter): Route
  close(route: Route): void
  receive(route: Route, endpoint: string, message: unknown):
    void | OcpiResponse
  deliveries(route: Route): Delivery[]
  acknowledge(route: Route, delivery: Delivery, response: { status_code: number, data?: unknown }): void
}
