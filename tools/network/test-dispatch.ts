// Dispatch helpers take contract constants. Misspelled values do not compile.
import {
  approveReturnVisit, ArrivalRefusal, CommandStatus, ConnectorStandard, createCompany, dispatchDriver, dispatchTechnician,
  FaultRecovery, FaultRefusal, FaultType, injectFault, Layout, PatienceLevel, readEquipment, readFaultCatalog,
  readFaults, readVehicleCatalog, RepairRefusal, ResetMode, restartCharger, TICK_HZ, VehicleType,
  type ActiveFault, type Arrival, type DispatchedArrival, type FaultEntry, type RepairOutcome, type ReturnVisit, type VehicleSpec,
} from '@kwt/host'

const company = createCompany({ networkId: 'west', sites: [{ site: 1, layout: Layout.Express }] })
const arrival: Arrival = {
  tick: TICK_HZ, location: 1, visit: 'guest', energy_kwh: 5,
  patience: PatienceLevel.High, vehicle: VehicleType.Sedan, inlet: ConnectorStandard.Ccs1,
}
const outcome = dispatchDriver(company, arrival)
const refused: boolean = outcome.status === CommandStatus.Rejected && outcome.reason === ArrivalRefusal.PastTick
// @ts-expect-error a misspelled vehicle class
dispatchDriver(company, { ...arrival, vehicle: 'sedann' })
// @ts-expect-error patience is a PatienceLevel
dispatchDriver(company, { ...arrival, patience: 'patient' })
const charger = readEquipment(company)[0].id
dispatchTechnician(company, { charger, incident: 1, priority: 2 })
const booked: RepairOutcome = dispatchTechnician(company, { charger, incident: 1, window: [0, TICK_HZ] })
const scheduled: boolean = booked.reason === RepairRefusal.AlreadyScheduled
// @ts-expect-error a window is [from, to]
dispatchTechnician(company, { charger, incident: 1, window: [0] })
// @ts-expect-error a misspelled repair refusal
const late: boolean = booked.reason === 'invalid_windw'
const visit: ReturnVisit = { incident: 1, revision: 3, estimated_cents: 2625 }
const approved = approveReturnVisit(company, { charger, visit, window: [0, TICK_HZ] })
const stale: boolean = approved.reason === RepairRefusal.VisitChanged || approved.reason === RepairRefusal.NeedsApproval
// @ts-expect-error a return visit keeps the original priority
approveReturnVisit(company, { charger, visit, priority: 2 })
// @ts-expect-error the operator must approve the estimate as well as the revision
approveReturnVisit(company, { charger, visit: { incident: 1, revision: 3 } })
const fault = injectFault(company, { tick: TICK_HZ, charger, fault: FaultType.PaymentError })
const duplicate: boolean = fault.reason === FaultRefusal.Duplicate
// @ts-expect-error a misspelled fault type
injectFault(company, { tick: TICK_HZ, charger, fault: 'PaymentErr' })
// @ts-expect-error a misspelled fault refusal
const misspelled: boolean = fault.reason === 'duplicat'
// @ts-expect-error KWT owns fault timing beyond the tick
injectFault(company, { tick: TICK_HZ, charger, fault: FaultType.PaymentError, delay: 5 })
const catalog: VehicleSpec[] = readVehicleCatalog()
const fits: string[] = catalog.filter(spec => spec.connectors.includes(ConnectorStandard.J1772)).map(spec => spec.model)
const byConnector = dispatchDriver(company, { tick: TICK_HZ, location: 1, visit: 'trip', connector: ConnectorStandard.J1772 })
const sent: DispatchedArrival | null | undefined = byConnector.arrival
const model: string | null | undefined = byConnector.arrival?.arrival.model
const mismatch: boolean = byConnector.reason === ArrivalRefusal.IncompatibleConnector
// @ts-expect-error a misspelled arrival refusal
const typo: boolean = byConnector.reason === 'incompatible_conector'
// @ts-expect-error a misspelled connector
dispatchDriver(company, { tick: TICK_HZ, location: 1, visit: 'trip', connector: 'J1771' })
const faults: FaultEntry[] = readFaultCatalog()
const restartable: FaultType[] = faults.filter(e => e.recovery === FaultRecovery.Restart).map(e => e.kind)
// @ts-expect-error a misspelled recovery
const typoRecovery: boolean = faults[0].recovery === 'restrat'
const active: ActiveFault[] = readFaults(company)
const incident: number | null | undefined = active[0]?.incident
restartCharger(company, charger)
restartCharger(company, charger, ResetMode.Immediate)
// @ts-expect-error a reset mode is a ResetMode
restartCharger(company, charger, 'hard')
