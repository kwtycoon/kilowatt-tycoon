import type { Server } from 'node:http'
import type { PollRequest, PollResponse } from '../contract.mjs'
import type { HostSaveReport } from '../sdk.mjs'
export type { CommandOutcome, Grant, PollRequest, PollResponse } from '../contract.mjs'

export interface Compatibility {
  game: string
  interface: number
  tick_hz: number
  layout_revisions: Record<string, unknown>
}

type Result<T> = T | Promise<T>

/** All four calls are private to the local host and may be asynchronous. */
export interface PlayerHost {
  compatibility(): Result<Compatibility>
  join(now: number): Result<string>
  leave(token: string): Result<void>
  poll(token: string, now: number, request: PollRequest): Result<PollResponse & { save_status?: HostSaveReport }>
}

/** Local example only. The caller advances and releases any supplied host. */
export function serve(directory: string, options?: { port?: number, host?: PlayerHost }): Promise<Server>
