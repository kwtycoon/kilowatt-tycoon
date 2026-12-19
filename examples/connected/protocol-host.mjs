// A private host restarts with an OCPP reply still in flight. All protocol
// messages in this example are local fixtures. No credentials or sockets.
import assert from 'node:assert/strict'
import { GameCompany, OcppStation, OcpiCpo } from './runtime.mjs'

for (const version of ['ocpp1.6', 'ocpp2.0.1']) {
  const configs = [{ site: 1, layout: 'Express', seed: 42, arrivals_until: 0 }]
  let company = GameCompany.live('demo', Date.now(), JSON.stringify(configs))
  company.step(1)
  const cabinet = JSON.parse(company.equipment())[0].id
  let station = new OcppStation(company, JSON.stringify(cabinet), version)
  let cpo = new OcpiCpo(company, '{}')
  station.connected()
  const [call, id, action] = JSON.parse(station.take_outbound()[0])
  assert.equal(call, 2)
  assert.equal(action, 'BootNotification')

  // Synchronize the adapters through the same event cursor. Persist any
  // external requests with the corresponding checkpoint before replying.
  station.sync(company)
  cpo.sync(company)
  const saved = {
    company: company.checkpoint(), station: station.checkpoint(company),
    cpo: cpo.checkpoint(company), boot: id,
  }
  station.free()
  cpo.free()
  company.free()

  company = GameCompany.restore(saved.company)
  station = OcppStation.restore(company, saved.station)
  cpo = OcpiCpo.restore(company, saved.cpo)
  const { utc } = JSON.parse(company.clock())
  station.receive(JSON.stringify([3, saved.boot, { status: 'Accepted', interval: 30, currentTime: utc }]))
  const response = JSON.parse(cpo.handle_request(JSON.stringify({ method: 'GET', path: 'locations' })))
  assert.equal(response.body.status_code, 1000)
  assert.equal(response.body.data.length, 1)
  console.log(version, 'resumed at', utc, 'with OCPI location', response.body.data[0].id)
  station.free()
  cpo.free()
  company.free()
}
