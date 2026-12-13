import assert from 'node:assert/strict'
import { click, key, shown } from './game-page.mjs'

const pad = [6, 5]
export const cabinet = 'Cabinet_' + pad.join('_')

// Refit the network starter to match the saved solo cabinet and parking
// geometry. Both views use Doc and a 500 kVA transformer at the entrance.
export async function firstStreet(app) {
  const site = app.step().sites[0]
  const build = (tool, tile) => app.arrange({ kind: 'build', tool, tile, kit: { finish: 0, swivel: false } })
  for (const charger of site.outlets) build('Sell', charger.pad)
  const lot = build('ChargerL2', pad).sites[0]
  assert.equal(lot.name, 'First Street Station')
  assert.equal(lot.property.hero.kind, 'Raccoon')
  assert.deepEqual(lot.property.transformers.map(t => [t.grid_pos, t.rating_kva]), [[[13, 1], 500]])
  assert.deepEqual(lot.outlets.map(c => c.pad), [pad])
  assert.equal(lot.property.cabinets[0].max_power_kw, 11.5)
  const solo = await app.solo()
  await key(solo, 'Digit5')
  await click(solo, 'BuildTarget_13_1', true)
  await solo.waitForFunction(() => window.__kwtycoon_bridge.cash === 947000)
  await key(solo, 'Escape')
  await shown(solo, 'Close station panel')
  await key(solo, 'Escape')
  await shown(solo, 'Close station panel', false)
  return solo
}
