import type { Server } from 'node:http'

export interface Compatibility {
  game: string
  interface: number
  tick_hz: number
  layout_revisions: Record<string, unknown>
}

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
  } | null
}

export interface CommandOutcome {
  tick: number
  event_cursor: number
  status: 'applied' | 'pending' | 'rejected'
  reason: string | null
}

export interface PollResponse {
  control: Grant
  replies: Array<{ request: number, outcome: CommandOutcome }>
  snapshot?: string
  resync?: boolean
}

type Result<T> = T | Promise<T>

/** All four calls are private to the local host and may be asynchronous. */
export interface PlayerHost {
  compatibility(): Result<Compatibility>
  join(now: number): Result<string>
  leave(token: string): Result<void>
  poll(token: string, now: number, request: PollRequest): Result<PollResponse>
}

/** Local example only. The caller advances and releases any supplied host. */
export function serve(directory: string, options?: { port?: number, host?: PlayerHost }): Promise<Server>
