import { id, record, SiteError } from './contract.js'

// One game cabinet has one power channel and one repair at a time.
// Select by connector ID before the renderer maps a lead to side A or B.
export const faultTypes = [
  'communication_error', 'stuck_connector', 'cable_damage', 'payment_error',
  'ground_fault', 'firmware_fault', 'cable_theft',
]

export function faultFor(entry, status, field, equipment, visit, warnings) {
  const offline = ['OUTOFORDER', 'OUT_OF_ORDER', 'FAULTED'].includes(status)
  if (!entry && !offline) return null
  if (!entry) {
    warnings.push({ code: 'SIMULATED_FAULT', field })
    return { type: 'cable_damage', source: 'simulated', connector_id: null }
  }
  const { path, value } = entry
  const { type, connector_id } = record(value, path)
  if (!faultTypes.includes(type)) throw new SiteError('INVALID_FAULT', path + '/type')
  if (!offline && !['UNKNOWN', 'UNAVAILABLE', 'INOPERATIVE'].includes(status)) {
    warnings.push({ code: 'STATUS_CONFLICT', field })
  }
  let connector = null
  if (connector_id !== undefined) {
    const key = id(connector_id, path + '/connector_id')
    const index = equipment.connectors.findIndex(c => id(c.id) === key)
    if (index < 0) throw new SiteError('UNKNOWN_CONNECTOR', path + '/connector_id', 'Unknown connector')
    if (type === 'stuck_connector' && visit && equipment.head !== null && equipment.head !== index) {
      throw new SiteError('CONFLICTING_CONNECTOR', path + '/connector_id')
    }
    equipment.head = index
    connector = equipment.connectors[index].id
    if (equipment.connectors.length > 1) warnings.push({ code: 'FAULT_AFFECTS_CABINET', field: path })
  }
  return { type, connector_id: connector, source: 'supplied' }
}
