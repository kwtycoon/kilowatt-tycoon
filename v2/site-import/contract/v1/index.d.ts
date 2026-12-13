// Generated from the v1 schemas by npm run contract. Edit the schemas, then regenerate.

/**
 * The game sends Ready, Accepted and one terminal Started or Failure. The host replies once with Open.
 */
export type SiteMessage = Ready | Open | Accepted | Started | Failure
/**
 * Kilowatt Tycoon v1. Send a single sanitized OCPI Location or a snapshot with optional session and game data. IDs compare case-insensitively.
 */
export type SiteSnapshot = Location | Site
/**
 * Charger pad tile [x, y]. The game verifies placement at startup.
 *
 * @minItems 2
 * @maxItems 2
 */
export type Pad = [number, number]
export type GameLead = 'J1772' | 'CCS1' | 'NACS' | 'MCS'

export interface Ready {
  type: 'kwt:ready'
  request_id: string
  contract_version: 1
  [k: string]: unknown
}
export interface Open {
  type: 'kwt:open'
  request_id: string
  contract_version: 1
  site: SiteSnapshot | null
  [k: string]: unknown
}
export interface Location {
  country_code: string
  party_id: string
  id: string
  name?: string
  parking_type?: string
  publish?: boolean
  /**
   * ISO 8601 date and time with an explicit timezone.
   */
  last_updated?: string
  evses: Evse[]
  [k: string]: unknown
}
export interface Evse {
  uid: string
  status:
    | 'AVAILABLE'
    | 'CHARGING'
    | 'OCCUPIED'
    | 'FINISHED'
    | 'SUSPENDED'
    | 'OUTOFORDER'
    | 'OUT_OF_ORDER'
    | 'FAULTED'
    | 'UNAVAILABLE'
    | 'INOPERATIVE'
    | 'BLOCKED'
    | 'RESERVED'
    | 'PLANNED'
    | 'UNKNOWN'
    | 'REMOVED'
  /**
   * ISO 8601 date and time with an explicit timezone.
   */
  last_updated?: string
  connectors?: Connector[]
  [k: string]: unknown
}
export interface Connector {
  id: string
  standard: string
  power_type?: string
  /**
   * Rated output in watts.
   */
  max_electric_power: number
  [k: string]: unknown
}
export interface Site {
  contract_version?: 1
  location: Location
  sessions?: Session[]
  /**
   * One current fault per EVSE UID. Omit connector_id for station-wide faults.
   */
  faults?: {
    [k: string]: Fault
  }
  /**
   * Cabinet ceiling in kW by EVSE UID. A zero ceiling inhibits delivery.
   */
  limits_kw?: {
    [k: string]: number
  }
  /**
   * One normalized reading per session ID. Omit when unknown. Do not also send a meter for that session.
   */
  measurements?: {
    [k: string]: Measurement
  }
  /**
   * One correlated OCPP 2.0.1 MeterValue per session ID.
   */
  meters?: {
    [k: string]: MeterValue
  }
  /**
   * Visual and battery hints by session ID.
   */
  vehicles?: {
    [k: string]: string | VehicleHint
  }
  traffic?: 'off' | 'low' | 'medium' | 'high'
  hero?: 'Mallard' | 'Ant' | 'Raccoon'
  layout?:
    | 'first-street'
    | 'quick-charge'
    | 'fleet-depot'
    | 'curbside'
    | 'scooter-alley'
    | 'marina'
    | 'dirtworks'
    | 'frostpeak'
  pads?: Pad[]
  /**
   * Optional transformer size in kVA.
   */
  transformer_kva?: number
}
export interface Session {
  id: string
  country_code: string
  party_id: string
  location_id: string
  evse_uid: string
  connector_id?: string
  status: 'ACTIVE' | 'COMPLETED' | 'INVALID' | 'PENDING' | 'RESERVATION'
  /**
   * ISO 8601 date and time with an explicit timezone.
   */
  start_date_time?: string
  /**
   * ISO 8601 date and time with an explicit timezone.
   */
  last_updated?: string
  /**
   * Delivered energy in kWh.
   */
  kwh?: number | null
  charging_periods?: Period[]
  [k: string]: unknown
}
export interface Period {
  /**
   * ISO 8601 date and time with an explicit timezone.
   */
  start_date_time: string
  dimensions: {
    type: string
    volume: number
    [k: string]: unknown
  }[]
  [k: string]: unknown
}
export interface Fault {
  type:
    | 'communication_error'
    | 'stuck_connector'
    | 'cable_damage'
    | 'payment_error'
    | 'ground_fault'
    | 'firmware_fault'
    | 'cable_theft'
  connector_id?: string
}
export interface Measurement {
  power_kw: number
  /**
   * ISO 8601 date and time with an explicit timezone.
   */
  measured_at: string
  source: 'instantaneous' | 'averaged' | 'estimated'
  [k: string]: unknown
}
export interface MeterValue {
  /**
   * ISO 8601 date and time with an explicit timezone.
   */
  timestamp: string
  sampledValue: {
    value: number
    measurand?: string
    location?: string
    phase?: string
    unitOfMeasure?: {
      unit?: string
      multiplier?: number
      [k: string]: unknown
    }
    [k: string]: unknown
  }[]
  [k: string]: unknown
}
export interface VehicleHint {
  type?: string | null
  capacity_kwh?: number | null
  /**
   * Percent.
   */
  target_soc?: number | null
  [k: string]: unknown
}
export interface Accepted {
  type: 'kwt:accepted'
  request_id: string
  contract_version: 1
  layout:
    | 'first-street'
    | 'quick-charge'
    | 'fleet-depot'
    | 'curbside'
    | 'scooter-alley'
    | 'marina'
    | 'dirtworks'
    | 'frostpeak'
  cabinets: number
  [k: string]: unknown
}
export interface Started {
  type: 'kwt:started'
  request_id: string
  contract_version: 1
  layout:
    | 'first-street'
    | 'quick-charge'
    | 'fleet-depot'
    | 'curbside'
    | 'scooter-alley'
    | 'marina'
    | 'dirtworks'
    | 'frostpeak'
  cabinets: number
  occupied_bays: number
  faulted_cabinets: number
  restored_sessions: number
  positions: Position[]
  warnings: Warning[]
  [k: string]: unknown
}
export interface Position {
  slot: number
  pad: Pad
  uid: string
  status:
    | 'AVAILABLE'
    | 'CHARGING'
    | 'OCCUPIED'
    | 'FINISHED'
    | 'SUSPENDED'
    | 'OUTOFORDER'
    | 'OUT_OF_ORDER'
    | 'FAULTED'
    | 'UNAVAILABLE'
    | 'INOPERATIVE'
    | 'BLOCKED'
    | 'RESERVED'
    | 'PLANNED'
    | 'UNKNOWN'
    | 'REMOVED'
  occupied: boolean
  restored_session: boolean
  vehicle_type: string | null
  connector_id: string | null
  connectors: Connector[]
  fault: FaultReport | null
  game_leads: GameLead[]
  game_connector: GameLead | null
  capacity_w: number
  limit_kw: number | null
  instantaneous_kw: number | null
  measurement: Measurement | null
  [k: string]: unknown
}
export interface FaultReport {
  type:
    | 'communication_error'
    | 'stuck_connector'
    | 'cable_damage'
    | 'payment_error'
    | 'ground_fault'
    | 'firmware_fault'
    | 'cable_theft'
  source: 'supplied' | 'simulated'
  connector_id: string | null
  game_lead: 'A' | 'B' | null
  [k: string]: unknown
}
export interface Warning {
  code: string
  field: string
  [k: string]: unknown
}
export interface Failure {
  type: 'kwt:error'
  request_id: string
  contract_version: 1
  code: string
  field: string
  [k: string]: unknown
}
