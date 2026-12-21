// Dispatch helpers take contract constants. Misspelled values do not compile.
import {
  ArrivalRefusal, CommandStatus, ConnectorStandard, createCompany, dispatchDriver, dispatchTechnician,
  Layout, PatienceLevel, readEquipment, VehicleType, type Arrival,
} from '@kwt/host'

const company = createCompany({ networkId: 'west', sites: [{ site: 1, layout: Layout.Express }] })
const arrival: Arrival = {
  tick: 30, location: 1, visit: 'guest', energy_kwh: 5,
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
// @ts-expect-error KWT chooses the visit window
dispatchTechnician(company, { charger, incident: 1, window: [0, 1] })
