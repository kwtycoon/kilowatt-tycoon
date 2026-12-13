import { test } from 'node:test'
import assert from 'node:assert/strict'
import { opening, readOpening } from '../../../assets/js/site/opening.js'
import { layouts } from '../../../assets/js/site/projection.js'

function location(count, dc = false) {
  return {
    id: 'site', name: 'Helsinki', country_code: 'FI', party_id: 'KWT',
    evses: Array.from({ length: count }, (_, i) => ({
      uid: String(i).padStart(3, '0'), status: 'AVAILABLE',
      connectors: [{ id: '1', standard: dc ? 'IEC_62196_T2_COMBO' : 'IEC_62196_T2',
        power_type: dc ? 'DC' : 'AC_3_PHASE', max_electric_power: dc ? 150000 : 11000 }],
    })),
  }
}

test('the link opens any of the eight layouts with the supplied name and inventory', async () => {
  assert.equal(new Set(layouts.map(l => l.id)).size, 8)
  for (const { id, sample, adaptive } of layouts) {
    const input = { location: location(sample), layout: id }
    const seed = await readOpening('#' + new URLSearchParams({ site: JSON.stringify(input) }))
    assert.equal(seed.layout, id)
    assert.equal(seed.name, input.location.name)
    assert.equal(seed.rows.length, sample)
    if (!adaptive) assert.throws(() => opening({ layout: id, location: location(sample + 1) }), /positions/)
  }
})

test('layout follows the use of the site, size follows installed EVSEs', () => {
  for (const n of [1, 2, 5, 8, 9, 24, 26, 32, 33]) {
    assert.equal(opening(location(n, true)).layout, 'quick-charge')
    assert.equal(opening(location(n)).layout, 'first-street')
    const street = { ...location(n + 1), parking_type: 'ON_STREET' }
    street.evses[n].status = 'REMOVED'
    street.evses[0].status = 'OUTOFORDER'
    const seed = opening(street)
    assert.equal(seed.layout, 'curbside')
    assert.equal(seed.rows.length, n)
    street.evses.reverse()
    assert.deepEqual(opening(street).rows, seed.rows)
    assert.equal(opening({ location: street, layout: 'fleet-depot' }).layout, 'fleet-depot')
  }
})

test('explicit pad order survives an unsorted direct handoff', () => {
  const data = location(2)
  data.evses.reverse()
  assert.deepEqual(opening({ location: data, pads: [[8, 5], [4, 5]] }).rows.map(r => r.uid), ['001', '000'])
})
