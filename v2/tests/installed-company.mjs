// A real installed host and its regular embedding page. The test owns the
// simulation clock. Only the application can grant control or apply a request.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { setImmediate } from 'node:timers/promises'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { embeddedTab, gameContext, button, click, paint, shown, state } from './game-page.mjs'
import { installHost } from './installed-host.mjs'
import { observe } from './company-page.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const game = resolve(root, process.env.KWT_GAME_DIST ?? 'target/kwt-game-web')

export async function installedCompany(t, {
  networkId, layout = 'FirstStreet', nowMs = Date.parse('2027-05-02T00:00:00Z'),
  sites, viewport = { width: 1280, height: 720 }, supervised = true,
}) {
  // Node runs after hooks in registration order. Capture and close the
  // tabs before the HTTP host goes away or teardown will fake a disconnect.
  const errors = []
  const ctx = await gameContext(t, { viewport, hasTouch: true, reducedMotion: 'reduce' }, async ctx => {
    for (const error of errors) t.diagnostic(error)
    for (const page of ctx.pages()) {
      const last = await state(page).catch(() => null)
      if (!last) continue
      const visible = Object.keys(last.elements).filter(k => last.elements[k].width > 0)
      t.diagnostic(JSON.stringify({ site: last.viewed_site_id, state: last.app_state,
        feedback: last.feedback, unread: last.unread, notices: last.notices,
        readings: last.readings, inspector: last.inspector, ledger: last.ledger, visible }))
    }
  })
  const installed = installHost(t, root)
  const sdk = await import(pathToFileURL(join(installed, 'examples/node.mjs')))
  const { Host, serve } = sdk
  let host = Host.live({
    networkId, nowMs,
    sites: sites ?? [24, 41].map(site => ({
      layout, site, seed: 42, utc_offset_seconds: 0, supervised,
      random_faults: false, arrivals_until: 0,
    })),
  })
  const writes = []
  let saveStatus
  let beforeCommand
  // Hold real receipts while later polls still carry observations. An
  // acknowledgement may itself trigger the next command in a placement drag.
  const delayed = []
  // Keep a stable endpoint across host restarts. Never put a connection
  // token or checkpoint into the trace or the assertion messages.
  const server = await serve(game, { host: {
    compatibility: () => host.compatibility(),
    join: now => host.join(now),
    leave: token => host.leave(token),
    poll(token, now, request) {
      const incoming = request.batch?.requests.find(r => r.intent.command)
      if (beforeCommand && incoming) {
        const race = beforeCommand
        beforeCommand = undefined
        race(incoming.intent.command)
      }
      const response = host.poll(token, now, request)
      for (const { id, intent } of request.batch?.requests ?? []) {
        if (intent.command) {
          const outcome = response.replies.find(r => r.request === id)?.outcome
          writes.push({ id, command: intent.command, outcome })
        }
      }
      const hold = delayed.find(r => !r.token)
      if (hold && incoming && response.replies.length) {
        hold.token = token
        hold.replies = response.replies
        response.replies = []
      }
      const index = delayed.findIndex(r => r.ready && r.token === token)
      if (index >= 0) {
        const [receipt] = delayed.splice(index, 1)
        response.replies.unshift(...receipt.replies)
      }
      return saveStatus ? { ...response, save_status: saveStatus } : response
    },
  } })
  t.after(() => server.close())
  t.after(() => host.company.free())
  const origin = 'http://127.0.0.1:' + server.address().port
  await ctx.route('**/*', route => new URL(route.request().url()).origin === origin
    ? route.continue() : route.abort())
  const tabs = []
  let frame
  function step(ticks = 1) {
    frame = JSON.parse(host.company.advance(ticks))
    return frame
  }
  return {
    sdk, ctx, origin, writes, tabs, step,
    get company() { return host.company },
    get frame() { return frame },
    async inspect(page, pad, touch = false) {
      const before = writes.length
      await click(page, 'Cabinet_' + pad.join('_'), touch)
      await shown(page, 'Close inspector')
      await shown(page, 'Garage · work on site', false)
      await shown(page, 'Cable protection', false)
      assert.equal(writes.length, before, 'inspection is local')
    },
    async visit(page, index) {
      if ((await state(page)).viewed_site_id !== frame.sites[index].id) {
        await button(page, 'Choose station')
        await click(page, 'VisitSite_' + frame.sites[index].id)
      }
      await observe(page, frame, index)
    },
    // Ask for a fresh baseline through the ordinary poll endpoint. Leave
    // the existing token and grant alone and keep all posted commands.
    async resync() {
      await Promise.all(tabs.map(async page => {
        const baseline = page.waitForResponse(async response => response.url() === origin + '/poll' &&
          (await response.json()).resync === true)
        await page.route('**/poll', route => {
          const { batch } = route.request().postDataJSON()
          return route.continue({ postData: JSON.stringify({ batch }) })
        }, { times: 1 })
        await baseline
        await paint(page)
      }))
    },
    reportSave(revision, state) {
      saveStatus = { network_id: networkId, revision, state }
    },
    // A test may start from a prepared installation. After a player joins,
    // every change must go through the installed host and its normal clock.
    loadFixture(checkpoint) {
      assert.equal(tabs.length, 0)
      const old = host
      host = new Host(sdk.GameCompany.restore(checkpoint))
      old.company.free()
      return step()
    },
    restart() {
      const old = host
      host = Host.restore(old.checkpoint())
      old.company.free()
    },
    // Only for setting up a lot, before anyone has joined.
    arrange(action, site = frame.sites[0].id) {
      assert.equal(tabs.length, 0)
      const { installation } = frame.sites.find(s => s.id === site)
      const result = JSON.parse(host.company.execute(JSON.stringify({
        network_id: networkId, site, installation, action,
      })))
      assert.equal(result.status, sdk.CommandStatus.Applied, result.reason)
      return step()
    },
    async join() {
      const tab = await embeddedTab(ctx, origin, errors)
      tabs.push(tab)
      tab.on('close', () => tabs.splice(tabs.indexOf(tab), 1))
      await observe(tab, frame)
      return tab
    },
    async solo() {
      const page = await ctx.newPage()
      page.on('pageerror', e => errors.push(e.message))
      const save = readFileSync(join(root, 'src/save/tests/fixtures/first-street.kwt'), 'utf8').trim()
      // Seed just the first navigation. Leaving a throwaway welcome page
      // while its protocol feed was importing raised a page error in Firefox.
      const seed = await page.addInitScript(s => localStorage.setItem('kwtycoon.company.a', s), save)
      await page.goto(origin + '/?view=3d&mute=1#play', { waitUntil: 'domcontentloaded' })
      await seed.dispose()
      await button(page, 'Continue company')
      await page.waitForFunction(() => {
        const b = window.__kwtycoon_bridge
        return b?.app_state === 'Playing' && b.perspective && b.cash === 997000 && b.elements.Cabinet_6_5
      })
      return page
    },
    async advance(ticks = 1) {
      // The guest accepts at most one simulated second at a time. Yield
      // between batches so long advances do not starve the HTTP clients.
      while (ticks > sdk.TICK_HZ) {
        step(sdk.TICK_HZ)
        ticks -= sdk.TICK_HZ
        await setImmediate()
      }
      step(ticks)
      await Promise.all(tabs.map(async page => {
        const id = (await state(page)).viewed_site_id
        await observe(page, frame, frame.sites.findIndex(s => s.id === id))
      }))
      return frame
    },
    // Correlate one actual UI action with the response to its HTTP batch.
    // Keep a separate step for tests that need to delay the observation.
    async command(page, trigger, status = sdk.CommandStatus.Applied, { defer = false, before } = {}) {
      const site = (await state(page)).viewed_site_id
      beforeCommand = before
      const hold = { ready: false }
      if (defer) delayed.push(hold)
      const received = page.waitForResponse(response => response.url() === origin + '/poll' &&
        response.request().postDataJSON().batch?.requests.some(r => r.intent.command))
      const [response] = await Promise.all([received,
        typeof trigger === 'string' ? button(page, trigger) : trigger()])
      const { requests } = response.request().postDataJSON().batch
      const delivered = (await response.json()).replies
      const replies = defer ? hold.replies : delivered
      if (defer) assert.deepEqual(delivered, [])
      assert.equal(requests.length, 1)
      const [{ id, intent: { command } }] = requests
      assert.equal(command.site, site)
      assert.equal(replies.length, 1)
      assert.equal(replies[0].request, id)
      const { outcome } = replies[0]
      assert.equal(outcome.status, status, outcome.reason ?? command.action.kind)
      return { command, outcome, id, async deliver() {
        assert.ok(defer && !hold.ready)
        const late = page.waitForResponse(async r => r.url() === origin + '/poll' &&
          (await r.json()).replies.some(x => x.request === id))
        hold.ready = true
        await late
        await paint(page)
      } }
    },
    check() {
      assert.equal(delayed.length, 0, 'undelivered command receipt')
      assert.deepEqual(errors, [])
    },
  }
}

export function serviceHost(t, networkId, seed = 42) {
  return installedCompany(t, {
    networkId, nowMs: Date.parse('2027-05-02T12:00:00Z'),
    viewport: { width: 1600, height: 900 },
    sites: [{ site: 1, layout: 'Express', seed, supervised: false, random_faults: false,
      utc_offset_seconds: 0, arrivals_until: 0 }],
  })
}

export async function handoff(a, b) {
  await button(b, 'Network control')
  await shown(a, 'Network control')
  await button(a, 'Network control')
  await shown(b, 'Release control')
}
