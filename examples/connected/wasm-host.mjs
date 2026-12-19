// One company, one clock. Each local connection can see and operate the same
// sites, but only the current controller may issue game commands.
import { randomUUID } from 'node:crypto'
import { GameCompany } from './runtime.mjs'

const demoSites = ['Express', 'Edison', 'FirstStreet', 'EightBay'].map((layout, i) => ({
  layout, site: i + 1, seed: 42, random_faults: false,
  utc_offset_seconds: [-43200, -28800, 19800, 36000][i],
  traffic_profile: 'accelerated', arrivals_until: 90,
}))

export class Host {
  // A host borrows the application company. Only demo() chooses a network.
  constructor(company, playerState) {
    const { network_id, sites, tick, event_cursor } = JSON.parse(company.advance(0))
    const saved = playerState === undefined ? undefined : JSON.parse(playerState)
    if (playerState !== undefined) {
      if (saved?.network !== network_id || saved.tick !== tick || saved.cursor !== event_cursor) {
        throw new Error('Player state belongs to a different network or tick, or a stale journal')
      }
      if (!saved.control || !Array.isArray(saved.tabs)) throw new Error('Missing player state')
    }
    this.company = company
    this.network = network_id
    this.sites = new Set(sites.map(site => site.id))
    this.control = saved?.control ?? { revision: 0, next: 1, owner: null, pending: null }
    this.tabs = new Map(saved?.tabs)
  }

  static demo(now) {
    return new Host(GameCompany.live('demo', now, JSON.stringify(demoSites)))
  }

  // Keep connection tokens and retry records private. With attached
  // protocols, use group.checkpoint(host.playerState()) for one atomic save.
  playerState() {
    const { tick, event_cursor } = JSON.parse(this.company.advance(0))
    return JSON.stringify({
      network: this.network, tick, cursor: event_cursor,
      control: this.control, tabs: [...this.tabs],
    })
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

  expire(now) {
    for (const [token, tab] of this.tabs) {
      if (now - tab.seen > 120_000) this.leave(token)
    }
  }

  // Only the application scheduler calls this. A late wake costs at most
  // one second per batch. Subsequent wakes catch up from the UTC epoch.
  wake(now) {
    this.expire(now)
    const due = this.company.ticks_due(now)
    this.company.step(Number(due > 30n ? 30n : due))
  }

  join(now) {
    this.expire(now)
    if (this.tabs.size >= 16) throw new Error('Local demo is full')
    const token = randomUUID()
    const tab = { name: 'Player ' + this.control.next++, seen: now, replies: [] }
    this.tabs.set(token, tab)
    if (this.tabs.size === 1) this.change(token, null)
    return token
  }

  change(owner, pending) {
    Object.assign(this.control, { owner, pending, revision: this.control.revision + 1 })
  }

  leave(token) {
    if (!this.tabs.delete(token)) return
    const { owner, pending } = this.control
    if (token === owner) this.change(null, null)
    else if (token === pending) this.change(owner, null)
  }

  grant(token) {
    const { revision, owner, pending } = this.control
    return {
      revision, owner: this.tabs.get(owner)?.name ?? null, yours: token === owner,
      requested_by: token === owner ? this.tabs.get(pending)?.name ?? null : null,
      waiting: token === pending,
    }
  }

  apply(token, revision, intent) {
    const { owner, pending } = this.control
    if (intent.control) {
      if (revision !== this.control.revision) return
      if (intent.control === 'request' && token !== owner && !pending) {
        if (owner) this.change(owner, token)
        else this.change(token, null)
      }
      if (intent.control === 'handoff' && token === owner && pending) this.change(pending, null)
      if (intent.control === 'release' && token === owner) this.change(null, null)
      return
    }
    const reject = reason => {
      const { tick, event_cursor } = JSON.parse(this.company.advance(0))
      return { tick, event_cursor, status: 'rejected', reason }
    }
    if (revision !== this.control.revision || token !== owner) return reject('Network control changed')
    const { command } = intent
    if (command.network_id !== this.network || !this.sites.has(command.site)) {
      return reject('Outside this network')
    }
    // execute decodes only GameCommand. Never route browser data to the
    // trusted operate, configure_scenario or dispatch_repair methods.
    try {
      return JSON.parse(this.company.execute(JSON.stringify(command)))
    } catch {
      return reject('Invalid game command')
    }
  }

  submit(token, tab, batch) {
    const { revision, requests } = batch
    if (!Number.isSafeInteger(revision) || !Array.isArray(requests) || requests.length > 32
      || Object.keys(batch).length !== 2) throw new Error('Invalid batch')
    // Validate the whole batch before applying any command. Every ID
    // identifies exactly one intent within this tab's grant revision.
    const entries = requests.map((entry, i) => {
      const { id, intent } = entry ?? {}
      if (!Number.isSafeInteger(id) || id <= (requests[i - 1]?.id ?? 0) || id > 0xffffffff
        || Object.keys(entry).length !== 2 || !intent || Object.keys(intent).length !== 1
        || !(intent.command || ['request', 'handoff', 'release'].includes(intent.control))) {
        throw new Error('Invalid request')
      }
      const body = JSON.stringify([revision, intent])
      if (id > (tab.replies.at(-1)?.id ?? 0)) return { id, body, intent }
      const previous = tab.replies.find(reply => reply.id === id)
      if (previous?.body !== body) throw new Error('Expired or conflicting request')
      return { previous }
    })
    const replies = []
    for (const { previous, id, body, intent } of entries) {
      const reply = previous ?? { id, body, outcome: this.apply(token, revision, intent) }
      if (!previous) {
        tab.replies.push(reply)
        if (tab.replies.length > 64) tab.replies.shift()
      }
      if (reply.outcome) replies.push({ request: reply.id, outcome: reply.outcome })
    }
    return replies
  }

  poll(token, now, { tick, cursor, batch }) {
    this.expire(now)
    const tab = this.tabs.get(token)
    if (!tab) throw new Error('Join again')
    tab.seen = now
    const replies = batch ? this.submit(token, tab, batch) : []
    const control = this.grant(token)
    const current = JSON.parse(this.company.clock()).tick
    if (tick === current) return { control, replies }
    if (Number.isSafeInteger(tick) && tick >= 0 && tick < current
        && Number.isSafeInteger(cursor) && cursor >= 0) {
      try {
        return { control, replies, snapshot: this.company.snapshot_since(BigInt(cursor)), resync: false }
      } catch {
        // A cursor outside retained history needs a new baseline and grant.
      }
    }
    return { control, replies, snapshot: this.company.advance(0), resync: true }
  }
}
