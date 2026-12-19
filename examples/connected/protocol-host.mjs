// A private host restarts with an OCPP reply still in flight. All protocol
// messages in this example are local fixtures. No credentials or sockets.
import assert from 'node:assert/strict'
import {
  createCompany, handleOcpi, Layout, OcpiMethod, OcpiModule,
  OcppAction, OcppVersion, readClock,
} from './runtime.mjs'
import { ProtocolGroup } from './protocol-group.mjs'

for (const version of Object.values(OcppVersion)) {
  const sites = [{ site: 1, layout: Layout.Express, seed: 42, arrivals_until: 0 }]
  const company = createCompany({ networkId: 'demo', sites })
  company.step(1)
  const active = ProtocolGroup.attach(company, { ocpp: version })
  const [station] = active.stations
  station.connected()
  const [call, id, action] = JSON.parse(station.take_outbound()[0])
  assert.equal(call, 2)
  assert.equal(action, OcppAction.BootNotification)

  // Synchronize the adapters through the same event cursor. Persist any
  // external requests with the corresponding checkpoint before replying.
  const saved = active.checkpoint({ boot: id })
  active.free()

  const { group, privateState } = ProtocolGroup.restore(saved)
  const [resumed] = group.stations
  resumed.disconnected()
  resumed.connected()
  assert.equal(JSON.parse(resumed.in_flight())[1], privateState.boot)
  assert.deepEqual(resumed.take_outbound(), [])
  const { utc } = readClock(group.company)
  resumed.receive(JSON.stringify([3, privateState.boot, { status: 'Accepted', interval: 30, currentTime: utc }]))
  const response = handleOcpi(group.cpo, { method: OcpiMethod.Get, path: OcpiModule.Locations })
  assert.equal(response.body.status_code, 1000)
  assert.equal(response.body.data.length, 1)
  console.log(version, 'resumed at', utc, 'with OCPI location', response.body.data[0].id)
  group.free()
}
