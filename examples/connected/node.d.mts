import type { Server } from 'node:http'
import type { GameCompany, OcppStation, OcpiCpo } from '../api.mjs'
export { GameCompany, OcppStation, OcpiCpo, release_manifest } from '../api.mjs'

export interface Grant {
  revision: number
  owner: string | null
  yours: boolean
  requested_by: string | null
  waiting: boolean
}

export interface PollRequest {
  tick?: number
  cursor?: number
  batch?: {
    revision: number
    requests: Array<{
      id: number
      intent: { control: 'request' | 'handoff' | 'release' } | { command: object }
    }>
  }
}

export interface PollResponse {
  control: Grant
  replies: Array<{ request: number, outcome: unknown }>
  snapshot?: string
  resync?: boolean
}

/** A player session layer borrowing one company. Player state contains private tokens. */
export class Host {
  constructor(company: GameCompany, playerState?: string)
  static demo(now: number): Host
  static restore(record: string): Host
  readonly company: GameCompany
  readonly network: string
  playerState(): string
  checkpoint(): string
  wake(now: number): void
  join(now: number): string
  leave(token: string): void
  poll(token: string, now: number, request: PollRequest): PollResponse
}

/** Local example only. The caller advances and releases any supplied host. */
export function serve(directory: string, options?: { port?: number, host?: Host }): Promise<Server>

type Adapter = OcppStation | OcpiCpo

/** Owns the company and all its adapters. Free the group once when finished. */
export class ProtocolGroup {
  constructor(company: GameCompany, stations: OcppStation[], cpo: OcpiCpo)
  static restore(saved: string): { group: ProtocolGroup, privateState?: unknown }
  readonly company: GameCompany
  readonly stations: readonly OcppStation[]
  readonly cpo: OcpiCpo
  readonly endpoints: readonly Adapter[]
  sync(): void
  take(adapter: Adapter): Array<{ id: number, command: Record<string, unknown>, outcome?: string }>
  execute(adapter: Adapter, id: number, allowed: boolean): string
  complete(adapter: Adapter, id: number): void
  checkpoint(privateState?: unknown): string
  free(): void
}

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
  readonly protocol: string
}
export interface Delivery {
  endpoint: string
  message: { id: number, method: string, path: string, body: unknown }
}

/** Bind trusted transport identities to adapters before accepting messages. */
export class ProtocolRoutes {
  constructor(assignments: Assignment[])
  open(network: string, peer: string, endpoint: string, adapter: Adapter): Route
  close(route: Route): void
  receive(route: Route, endpoint: string, message: unknown):
    void | { status: number, headers: Record<string, string>, body: unknown }
  deliveries(route: Route): Delivery[]
  acknowledge(route: Route, delivery: Delivery, response: { status_code: number, data?: unknown }): void
}
