import { number, record, SiteError, time } from './contract.js'

// An OCPP 2.0.1 MeterValue may include phases, registers and other data.
// Only a unique explicit total at the outlet is an instantaneous candidate.
function outlet(meter, path) {
  const { timestamp, sampledValue } = record(meter, path)
  const field = path + '/sampledValue'
  if (!Array.isArray(sampledValue)) throw new SiteError('INVALID_METER', field)
  const samples = sampledValue.filter((s, i) =>
    record(s, field + '/' + i).measurand === 'Power.Active.Import' && s.phase == null && s.location === 'Outlet')
  const sample = samples[0]
  const { unit, multiplier = 0 } = sample?.unitOfMeasure ?? {}
  let power_kw = null
  if (samples.length === 1 && ['W', 'kW'].includes(unit) &&
      Number.isSafeInteger(multiplier) && sample.value != null) {
    const key = field + '/' + sampledValue.indexOf(sample) + '/value'
    power_kw = number(number(sample.value, key) * 10 ** multiplier / (unit === 'W' ? 1000 : 1), key)
  }
  return { power_kw, measured_at: timestamp, source: 'instantaneous' }
}

export function reading(meter, measurement, start, now, warnings) {
  if (meter && measurement) throw new SiteError('CONFLICTING_POWER', measurement.path)
  if (!meter && !measurement) return { kw: null, measurement: null }
  const { value, path } = meter ?? measurement
  const { power_kw, measured_at, source } = meter ? outlet(value, path) : record(value, path)
  const at = time(measured_at, path + (meter ? '/timestamp' : '/measured_at'))
  if (!['instantaneous', 'averaged', 'estimated'].includes(source)) {
    throw new SiteError('INVALID_SOURCE', path + '/source')
  }
  if (power_kw == null) {
    if (!meter) throw new SiteError('INVALID_NUMBER', path + '/power_kw')
    warnings.push({ code: 'METER_IGNORED', field: path })
    return { kw: null, measurement: null }
  }
  number(power_kw, path + '/power_kw')
  const code = source !== 'instantaneous' ? 'NON_INSTANTANEOUS_POWER'
    : at > now || now - at > 60_000 || at < start ? 'STALE_POWER' : null
  if (code) warnings.push({ code, field: path })
  return { kw: code ? null : power_kw, measurement: { power_kw, measured_at, source } }
}
