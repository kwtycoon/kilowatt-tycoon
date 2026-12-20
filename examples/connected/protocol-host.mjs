// A private host restarts with an OCPP reply still in flight. All protocol
// messages in this example are local fixtures. No credentials or sockets.
import assert from 'node:assert/strict'
import {
  createCompany, handleOcpi, Layout, OcpiMethod, OcpiModule,
  OcpiStatus, OcppAction, OcppMessageType, OcppVersion, readClock, receiveOcpp, takeOcpp,
} from './runtime.mjs'
import { ProtocolGroup } from './protocol-group.mjs'

// A real host opens the charger's WebSocket here. After every sync it sends
// take_outbound(), and closes the socket once reachable() turns false.
function connect(station) {
  assert.ok(station.reachable())
  station.connected()
}

for (const version of Object.values(OcppVersion)) {
  const sites = [{ site: 1, layout: Layout.Express, seed: 42, arrivals_until: 0 }]
  const company = createCompany({ networkId: 'demo', sites })
  company.step(1)
  const active = ProtocolGroup.attach(company, { ocpp: version })
  const [station] = active.stations
  connect(station)
  const [[call, id, action]] = takeOcpp(station)
  assert.equal(call, OcppMessageType.Call)
  assert.equal(action, OcppAction.BootNotification)

  // Synchronize the adapters through the same event cursor. Persist any
  // external requests with the corresponding checkpoint before replying.
  const saved = active.checkpoint({ boot: id })
  active.free()

  const { group, privateState } = ProtocolGroup.restore(saved)
  const [resumed] = group.stations
  resumed.disconnected()
  connect(resumed)
  assert.equal(JSON.parse(resumed.in_flight())[1], privateState.boot)
  assert.deepEqual(takeOcpp(resumed), [])
  const { utc } = readClock(group.company)
  receiveOcpp(resumed, [
    OcppMessageType.CallResult, privateState.boot, { status: 'Accepted', interval: 30, currentTime: utc },
  ])
  const response = handleOcpi(group.cpo, { method: OcpiMethod.Get, path: OcpiModule.Locations })
  assert.equal(response.body.status_code, OcpiStatus.Success)
  assert.equal(response.body.data.length, 1)
  console.log(version, 'resumed at', utc, 'with OCPI location', response.body.data[0].id)
  group.free()
}
