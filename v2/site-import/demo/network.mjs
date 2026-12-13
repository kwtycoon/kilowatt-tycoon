// A synthetic CSMS. Time belongs to the source, even with no viewers.
const owner = { country_code: 'CA', party_id: 'KWT' }
const templates = [
  { ...owner, id: 'depot', name: 'Lakeshore Depot', layout: 'fleet-depot', hero: 'Mallard',
    bays: Array.from({ length: 20 }, (_, i) => 'DC-' + String(i + 1).padStart(2, '0')),
    ratings: [350, ...Array(19).fill(150)], limits_kw: { 'DC-01': 120, 'DC-02': 75 } },
  { ...owner, id: 'harbour', name: 'Harbourfront Station', layout: 'first-street',
    bays: ['DC-01', 'DC-02', 'DC-03', 'DC-04', 'AC-05', 'AC-06', 'DC-07', 'DC-08'],
    ratings: [350, 50, 150, 350, 11.5, 11.5, 50, 150] },
  { ...owner, id: 'junction', name: 'Junction Plaza', layout: 'fleet-depot', hero: 'Ant',
    pads: [[6, 16], [17, 17], [21, 16], [10, 17]],
    bays: ['DC-11', 'DC-12', 'DC-13', 'DC-14'], ratings: [150, 150, 150, 350] },
  { ...owner, id: 'express', name: 'Quick Charge Express', layout: 'quick-charge', hero: 'Raccoon',
    bays: ['DC-21', 'DC-22'], ratings: [150, 350] },
  { ...owner, id: 'canal', name: 'Canal Street', layout: 'curbside', parking_type: 'ON_STREET',
    bays: ['AC-71', 'AC-72'], ratings: [11.5, 11.5] },
  { ...owner, id: 'marina', name: 'Breakwater Marina', layout: 'marina',
    pads: [[10, 13], [13, 13], [11, 8]], bays: ['AC-31', 'AC-32', 'AC-33'], ratings: [11.5, 11.5, 11.5] },
  { ...owner, id: 'scooters', name: 'Scooter Alley', layout: 'scooter-alley', hero: 'Ant',
    pads: [[5, 7], [11, 11], [20, 16]], bays: ['AC-41', 'AC-42', 'AC-43'], ratings: [11.5, 11.5, 11.5] },
  { ...owner, id: 'quarry', name: 'Dirtworks Depot', layout: 'dirtworks', hero: 'Ant',
    pads: [[16, 10], [12, 10], [20, 10], [8, 10]],
    bays: ['DC-51', 'DC-52', 'DC-53', 'DC-54'], ratings: [1000, 1000, 1000, 1000] },
  { ...owner, id: 'resort', name: 'Frostpeak Resort', layout: 'frostpeak',
    pads: [[7, 7], [9, 12], [9, 7]], bays: ['AC-61', 'AC-62', 'AC-63'], ratings: [11.5, 11.5, 11.5] },
  { ...owner, id: 'service', name: 'Riverside Service Plaza', layout: 'quick-charge',
    bays: ['DC-83', 'DC-81', 'DC-82', 'DC-84'], ratings: [350, 150, 350, 150],
    faults: { 'DC-81': { type: 'cable_damage', connector_id: '2' }, 'DC-82': { type: 'firmware_fault' } } },
]
export const label = 'Demo CSMS'
export const interval = 2_000

export function inventory(site) {
  return site.ratings.map((kw, i) => {
    const ac = kw === 11.5
    const uid = site.bays[i]
    const nacs = 'SAE_J3400', ccs = 'IEC_62196_T1_COMBO'
    const leads = ac ? [uid === 'AC-06' ? nacs : 'IEC_62196_T1']
      : kw === 1000 ? ['MCS'] : kw === 50 || site.id === 'junction' || site.id === 'depot' ? [ccs, ccs]
        : i === 3 ? [nacs, nacs] : [ccs, nacs]
    return {
      uid,
      connectors: leads.map((standard, index) => ({
        id: String(index + 1), standard,
        format: 'CABLE', power_type: ac ? 'AC_1_PHASE' : 'DC', max_electric_power: kw * 1000,
      })),
    }
  })
}

// Each bay has a repeating schedule. Power is delivered kW, capacity is
// battery kWh. Harbourfront starts at 185 kW on a 350 kW cabinet.
const fleets = {
  // One clear bay lets the operator open a job at the board while the other
  // nineteen are occupied. The first vehicle draws 85 kW on a 120 kW limit.
  depot: ['Toronto', 'Fleet depot', 'fleet', Array.from({ length: 20 }, (_, i) => [
    ['bus', 'semi', 'tractor', 'pickup'][i % 4],
    i === 1 ? null : [85, 95, 60, 90][i % 4],
    [420, 600, 240, 180][i % 4],
  ])],
  harbour: ['Toronto', 'Street hub', 'first-street', [
    ['crossover', 185, 86], ['compact', 38, 49], ['sedan', 110, 82], ['pickup', 215, 140],
    ['suv', 9, 92], ['compact', 6.6, 50], ['sedan', 0, 62], ['suv', 122, 89],
  ]],
  junction: ['Mississauga', 'Fleet depot', 'fleet', [
    ['bus', 122, 320], ['tractor', 40, 120], ['semi', 140, 520], ['bus', 285, 480],
  ]],
  express: ['Vaughan', 'Quick charge', 'quickcharge', [
    ['sedan', 93, 70], ['pickup', 227, 127],
  ]],
  canal: ['Ottawa', 'Curbside', 'curbside', [
    ['compact', 6.8, 48], ['sedan', 9, 80],
  ]],
  marina: ['Kingston', 'Marina', 'marina', [
    ['speedboat', 9, 50], ['speedboat', 10, 62], ['camper_van', 9, 80],
  ]],
  scooters: ['Montréal', 'Two wheels', 'scooter', [
    ['scooter', 3, 9], ['motorcycle', 7, 18], ['scooter', 3.5, 6.5],
  ]],
  quarry: ['Sudbury', 'Industrial', 'dirtworks', [
    ['haul_truck', 810, 1400], ['wheel_loader', 360, 540], ['excavator', 470, 690], ['bulldozer', 400, 760],
  ]],
  resort: ['Mont-Tremblant', 'Mountain resort', 'frostpeak', [
    ['snowmobile', 6, 25], ['snowmobile', 6.5, 26], ['snowmobile', 7, 22],
  ]],
  service: ['Québec', 'Service · 2 faults', 'quickcharge', [
    ['pickup', 100, 140], ['sedan', 0, 65], ['suv', 0, 92], ['sedan', null, 65],
  ]],
}

export const sites = templates.map(site => {
  const [city, style, photo, fleet] = fleets[site.id]
  return { ...site, city, style, photo, fleet, equipment: inventory(site) }
})

// Integrate from the session start instead of summing rounded meter
// samples. Rendering speed and background-tab throttling cannot lose kWh.
export function visit([vehicle, kw, capacity], index, seconds) {
  if (kw === null) return { status: 'AVAILABLE' }
  if (kw === 0) return { status: 'OUTOFORDER' }
  const initial = 12 + (index * 7) % 22
  const target = 88 + (index % 3) * 4
  const duration = (target - initial) / 100 * capacity * 3600 / kw
  const idle = Math.min(360, duration * .30)
  const cycle = duration + idle
  const elapsed = seconds + (index === 1 ? duration + idle * .25 : duration * ((.27 + index * .21) % 1))
  const age = elapsed % cycle
  if (age >= duration) return { status: 'AVAILABLE' }
  const kwh = kw * age / 3600
  return {
    status: 'CHARGING', vehicle, kw, kwh, soc: initial + kwh * 100 / capacity,
    age, cycle: Math.floor(elapsed / cycle), target, capacity,
  }
}

export function observe(site, seconds, now = Date.now()) {
  const { country_code, party_id, id, name, layout, hero, pads, fleet, equipment, limits_kw } = site
  const timestamp = new Date(now).toISOString()
  const visits = fleet.map((seed, i) => visit(seed, i, seconds))
  const sessions = [], vehicles = {}, meters = {}
  const evses = equipment.map((unit, i) => {
    const v = visits[i]
    if (v.status === 'CHARGING') {
      const key = unit.uid + '-' + (v.cycle + 1)
      const start = new Date(now - v.age * 1000).toISOString()
      sessions.push({
        country_code, party_id, id: key, location_id: id, evse_uid: unit.uid,
        connector_id: i === 2 && unit.connectors.length > 1 ? '2' : '1',
        start_date_time: start, last_updated: timestamp, status: 'ACTIVE', kwh: v.kwh,
        charging_periods: [{ start_date_time: timestamp,
          dimensions: [{ type: 'STATE_OF_CHARGE', volume: v.soc }] }],
      })
      vehicles[key] = { type: v.vehicle, capacity_kwh: v.capacity, target_soc: v.target }
      meters[key] = { timestamp, sampledValue: [{
        measurand: 'Power.Active.Import', location: 'Outlet', value: v.kw, unitOfMeasure: { unit: 'kW' },
      }] }
    }
    return { ...unit, status: v.status, last_updated: timestamp }
  })
  return {
    visits,
    // The street example uses only OCPI parking data to choose its map.
    snapshot: {
      contract_version: 1, layout: site.parking_type ? undefined : layout, hero, pads, limits_kw, faults: site.faults,
      location: { country_code, party_id, id, name, parking_type: site.parking_type, evses },
      sessions, vehicles, meters,
    },
  }
}
