// View contract for the Rust Simulation. All money in USD, power in kW, energy in kWh.
export type Action = 'build' | 'upgrade' | 'reboot' | 'repair' | 'price' | 'limit'
export type Status = 'empty' | 'available' | 'charging' | 'fault' | 'rebooting' | 'repairing'

export interface Model {
  name: string
  power: number
  cost: number
}

export interface Bay {
  id: number // 1..8
  model: number // index into Snapshot.models, 0 = vacant
  status: Status
  fault: 'communication' | 'cable' | null
  vehicle: number | null // arrival ID, stable across updates
  power: number // allocated now
  progress: number // 0..1, session fraction or service fraction when repairing/rebooting
  remaining: number // sim minutes for session at current power, or active service, else 0
  patience: number | null // sim minutes for waiting driver
  energy: number // delivered this session
  sessions: number // completed here today
}

export interface Report {
  day: number
  energy: number
  revenue: number
  costs: number // energy, demand fee and repairs
  demandFee: number // included in costs
  investment: number // hardware
  bonus: number
  profit: number // revenue + bonus - costs, before investment
  sessions: number
  lost: number
  peak: number // highest 15-minute average
}

export interface Snapshot {
  day: number
  minute: number // since midnight
  cash: number
  rating: number
  load: number
  limit: number // 100..500 in steps of 10
  capacity: number
  peakRate: number // dollars per kW of peak over the daily allowance
  allowance: number
  price: number // 0.20..0.90 in steps of 0.01
  baseDemand: number // arrivals per hour at $0.48 per kWh
  demand: number // prospective arrivals per hour at current price
  queue: number
  bays: Bay[]
  models: Model[] // upgrades cost the difference, available bays only
  repairCost: number // cable faults require a technician, one job at a time
  reports: Report[] // newest first, today is always reports[0]
  goal: { title: string; current: number; target: number; reward: number; complete: boolean }
  events: { day: number; minute: number; text: string; bay: number | null }[] // newest first
}

// Preview the next price with the station's current time-of-day traffic.
export function previewDemand(state: Snapshot, price: number): number {
  return Math.max(1, Math.round(state.baseDemand * (196 - 2 * Math.round(price * 100)) / 100))
}
