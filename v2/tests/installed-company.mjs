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
  t.after(() => host.company.free())
  const writes = []
  let saveStatus
  let beforeCommand
  // Hold one real receipt while later polls still carry observations. Never
  // route it to a replacement tab or to an observer sharing the same site.
  let delayed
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
      if (delayed && !delayed.token && response.replies.length) {
        delayed.token = token
        delayed.replies = response.replies
        response.replies = []
      } else if (delayed?.ready && delayed.token === token) {
        response.replies.unshift(...delayed.replies)
        delayed = undefined
      }
      return saveStatus ? { ...response, save_status: saveStatus } : response
    },
  } })
  t.after(() => server.close())
  const origin = 'http://127.0.0.1:' + server.address().port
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
      await page.goto(origin + '/?mute=1', { waitUntil: 'domcontentloaded' })
      await page.evaluate(s => localStorage.setItem('kwtycoon.company.a', s), save)
      await page.goto(origin + '/?view=3d&mute=1#play', { waitUntil: 'domcontentloaded' })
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
      if (defer) {
        assert.ok(!delayed)
        delayed = { ready: false }
      }
      const received = page.waitForResponse(response => response.url() === origin + '/poll' &&
        response.request().postDataJSON().batch?.requests.some(r => r.intent.command))
      const [response] = await Promise.all([received,
        typeof trigger === 'string' ? button(page, trigger) : trigger()])
      const { requests } = response.request().postDataJSON().batch
      const delivered = (await response.json()).replies
      const replies = defer ? delayed.replies : delivered
      if (defer) assert.deepEqual(delivered, [])
      assert.equal(requests.length, 1)
      const [{ id, intent: { command } }] = requests
      assert.equal(command.site, site)
      assert.equal(replies.length, 1)
      assert.equal(replies[0].request, id)
      const { outcome } = replies[0]
      assert.equal(outcome.status, status, outcome.reason ?? command.action.kind)
      return { command, outcome, id, deliver: () => {
        assert.ok(defer && delayed && !delayed.ready)
        delayed.ready = true
      } }
    },
    check() { assert.deepEqual(errors, []) },
  }
}
