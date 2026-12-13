import type { Accepted, Failure, Ready, SiteSnapshot, Started, Warning } from './contract/v1/index.js'
export type * from './contract/v1/index.js'

export const VERSION: 1
export class SiteError extends Error {
  constructor(code: string, field?: string, message?: string)
  code: string
  field: string
}
export type SiteEvent = Ready | Accepted | Started | Failure
/** Throws SiteError for invalid input. Pass the original snapshot to the game. */
export function validateSnapshot(input: unknown, now?: number): {
  layout: Started['layout']
  cabinets: number
  warnings: Warning[]
}
/** Mount one location. The callback runs once per new iframe document. */
export function mountSite(
  frame: HTMLIFrameElement,
  gameURL: string | URL,
  current: () => SiteSnapshot | Promise<SiteSnapshot>,
  onEvent?: (event: SiteEvent) => void,
): { close(): void }
