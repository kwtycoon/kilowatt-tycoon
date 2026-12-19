// One company, one clock. Each local connection can see and operate the same
// sites, but only the current controller may issue game commands.
import { randomUUID } from 'node:crypto'
import { encode } from '../encode.mjs'
import { createCompany, GameCompany, Layout, release_manifest, TICK_HZ, TrafficProfile } from './runtime.mjs'

const demoSites = [Layout.Express, Layout.Edison, Layout.FirstStreet, Layout.EightBay].map((layout, i) => ({
  layout, site: i + 1, seed: 42, random_faults: false,
  utc_offset_seconds: [-43200, -28800, 19800, 36000][i],
  traffic_profile: TrafficProfile.Accelerated, arrivals_until: 90,
}))

export class Host {
  // A host borrows the application company. Only demo() chooses a network.
  constructor(company, playerState) {
    if (playerState !== undefined) company.restore_players(playerState)
    this.company = company
    this.network = company.network_id()
  }

  compatibility() {
    return JSON.parse(release_manifest())
  }

  static live(options) {
    return new Host(createCompany(options))
  }

  static demo(now) {
    return Host.live({ networkId: 'demo', nowMs: now, sites: demoSites })
  }

  // Keep connection tokens and retry records private. With attached
  // protocols, use group.checkpoint(host.playerState()) for one atomic save.
  playerState() {
    return this.company.player_state()
  }

  checkpoint() {
    return JSON.stringify({ company: this.company.checkpoint(), players: this.playerState() })
  }

  static restore(record) {
    const { company, players } = JSON.parse(record)
    if (typeof players !== 'string') throw new Error('Missing player state')
    const restored = GameCompany.restore(company)
    try {
      return new Host(restored, players)
    } catch (error) {
      restored.free()
      throw error
    }
  }

  // Only the application scheduler calls this. A late wake costs at most
  // one second per batch. Subsequent wakes catch up from the UTC epoch.
  wake(now) {
    this.company.expire_players(now)
    const due = this.company.ticks_due(now)
    this.company.step(Number(due > BigInt(TICK_HZ) ? TICK_HZ : due))
  }

  // The same PlayerSessions code handles grants, retries and journal
  // recovery in native Rust, Node and filesystem-free Wasm deployments.
  join(now) {
    const token = randomUUID()
    this.company.join_player(token, now)
    return token
  }

  leave(token) {
    this.company.leave_player(token)
  }

  poll(token, now, request) {
    return JSON.parse(this.company.poll_player(token, now, encode(request)))
  }
}
