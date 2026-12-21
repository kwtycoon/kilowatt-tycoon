// Real game controls used by the in-process fixture and the installed host.
import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { chromium, firefox } from 'playwright'

// Under Xvfb, Mesa can run both full-resolution WebGL views on the CPU.
// Keep the viewports and all interaction and pixel checks identical.
const mesa = process.platform === 'linux' && !!process.env.DISPLAY && process.env.LIBGL_ALWAYS_SOFTWARE === '1'
const state = page => page.evaluate(() => window.__kwtycoon_bridge)

const engine = process.env.KWT_BROWSER ?? 'chromium'

async function launch(dpr) {
  if (engine === 'firefox') {
    return firefox.launch({
      firefoxUserPrefs: {
        'media.volume_scale': '0.0',
        // Match ResizeObserver's physical box as well as devicePixelRatio.
        ...(dpr ? { 'layout.css.devPixelsPerPx': dpr.toFixed(1) } : {}),
        ...(mesa ? { 'webgl.force-enabled': true } : {}),
      },
    })
  }
  assert.equal(engine, 'chromium', 'KWT_BROWSER must be chromium or firefox')
  return chromium.launch({
    ...(dpr ? { channel: 'chromium' } : {}),
    args: ['--enable-webgl', '--mute-audio', '--disable-background-timer-throttling',
      '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows',
      ...(dpr ? ['--force-device-scale-factor=' + dpr, '--enable-gpu'] : []),
      ...(process.platform === 'darwin' ? ['--use-gl=angle', '--use-angle=metal', '--enable-gpu']
        : mesa ? ['--use-gl=angle', '--use-angle=gl', '--ignore-gpu-blocklist', '--enable-gpu']
        : ['--enable-unsafe-swiftshader'])],
  })
}

// Use one browser per test. Keep an optional trace and the final frame of
// each tab on failure. Never include the private host's checkpoint in them.
async function gameContext(t, options, onFailure) {
  const browser = await launch(options.deviceScaleFactor)
  const output = process.env.KWT_BROWSER_ARTIFACTS
  const dir = output && resolve(output, engine, t.name.replace(/[^a-zA-Z0-9-]+/g, '-'))
  let ctx
  t.after(async () => {
    try {
      if (!ctx) return
      if (!t.passed && onFailure) await onFailure(ctx)
      if (dir) {
        if (!t.passed) {
          mkdirSync(dir, { recursive: true })
          for (const [i, page] of ctx.pages().entries()) {
            await page.screenshot({ path: resolve(dir, 'tab-' + i + '.png'), timeout: 8000 })
              .catch(error => t.diagnostic(error.message))
          }
        }
        await ctx.tracing.stop(t.passed ? {} : { path: resolve(dir, 'trace.zip') })
      }
    } finally {
      await browser.close()
    }
  })
  t.diagnostic(engine + ' ' + browser.version() + (mesa ? ' (Mesa software)' : ''))
  ctx = await browser.newContext(options)
  ctx.setDefaultTimeout(mesa ? 150_000 : 60_000)
  // Firefox under Xvfb captures both windows at the compositor rate, even
  // while WebGL is idle. A single failed handoff generated 2 GiB. Keep
  // the actions, sources, final tab images and explicit HUD captures.
  if (dir) await ctx.tracing.start({ screenshots: !(mesa && engine === 'firefox'), sources: true })
  return ctx
}

const paint = page => page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))
const button = (page, name) => click(page, 'Button_' + name)
const tap = (page, name) => click(page, 'Button_' + name, true)
const shown = (page, name, show = true) => page.waitForFunction(({ name, show }) => {
  const box = window.__kwtycoon_bridge?.elements['Button_' + name]
  return (box?.width > 0) === show
}, { name, show })

// The snapshot and the labels which project it can land one frame apart.
async function readings(page, values) {
  await page.waitForFunction(expected => {
    const actual = window.__kwtycoon_bridge?.readings
    return actual && Object.entries(expected).every(([name, text]) => actual[name] === text)
  }, values, { timeout: mesa ? 30_000 : 10_000 }).catch(async error => {
    const actual = (await state(page)).readings
    for (const [name, text] of Object.entries(values)) assert.equal(actual[name], text, name)
    throw error
  })
}

async function click(page, key, touch = false) {
  await page.bringToFront()
  try {
    await page.waitForFunction(k => window.__kwtycoon_bridge?.elements[k]?.width > 0, key)
  } catch (error) {
    const buttons = Object.entries((await state(page)).elements).filter(([, e]) => e.width > 0)
    throw new Error('Missing ' + key + ', visible ' + buttons.map(([k]) => k).join(', '), { cause: error })
  }
  await paint(page)
  const box = (await state(page)).elements[key]
  if (key.startsWith('Button_')) {
    const { width, height } = page.viewportSize()
    assert.ok(box.x >= 0 && box.x + box.width <= width && box.y >= 0 && box.y + box.height <= height,
      key + ' is clipped at ' + width + ' × ' + height + ' ' + JSON.stringify(box))
  }
  const x = box.x + box.width / 2
  const y = box.y + box.height / 2
  if (touch) {
    await page.touchscreen.tap(x, y)
    await paint(page)
    return
  }
  await page.mouse.move(x, y)
  await paint(page)
  await page.mouse.down()
  // Keep the press through a frame even on software WebGL.
  await paint(page)
  await page.mouse.up()
  await paint(page)
}

async function key(page, code) {
  await page.bringToFront()
  await page.keyboard.down(code)
  await paint(page)
  await page.keyboard.up(code)
  await paint(page)
}

const feedback = (page, text) => page.waitForFunction(text =>
  window.__kwtycoon_bridge?.feedback?.includes(text), text)

async function capture(page, role, panel) {
  const output = process.env.KWT_HUD_CAPTURES
  if (!output) return
  const { width, height } = page.viewportSize()
  mkdirSync(output, { recursive: true })
  await page.screenshot({ path: resolve(output, `${role}-${width}x${height}-${panel}.png`) })
}

async function embeddedTab(ctx, url, errors) {
  const p = await ctx.newPage()
  p.on('pageerror', e => errors.push(e.message))
  // Only time the public endpoints. The request carries a private tab ID.
  let last
  p.on('request', request => {
    if (request.method() !== 'POST') return
    for (const path of ['/join', '/poll']) {
      if (request.url() === url + path) last = { path, start: Date.now() }
    }
  })
  p.on('console', m => {
    if (/panicked|unreachable|Tried inserting the resource|Rejoining local network/.test(m.text())) {
      const index = errors.push(m.text()) - 1
      // Firefox prints a handle for DOMExceptions. Capture only the error
      // class so a timeout is distinguishable from a refused request.
      if (m.text().startsWith('Rejoining local network')) {
        if (last) errors[index] += ' after ' + last.path + ' (' + (Date.now() - last.start) + ' ms)'
        m.args()[1]?.evaluate(error => error?.name).then(name => {
          if (name) errors[index] += ' (' + name + ')'
        }).catch(() => {}) // A closing page can dispose the handle.
      }
    }
  })
  // Time loading separately from applying the first snapshot. With another
  // live view, Mesa can spend nearly three minutes starting WebGL. Once the
  // host grants a seat the HUD should be ready well inside its idle lease.
  const [join] = await Promise.all([
    p.waitForResponse(r => r.url() === url + '/join' && r.request().method() === 'POST',
      { timeout: mesa && ctx.pages().length > 1 ? 210_000 : undefined }),
    p.goto(url + '/?network&mute=1', { waitUntil: 'domcontentloaded' }),
  ])
  assert.equal(join.status(), 200, 'host refused the initial join')
  await p.waitForFunction(() => window.__kwtycoon_bridge?.app_state === 'Playing' &&
    window.__kwtycoon_bridge.perspective && document.getElementById('game-launch').hidden,
  null, { timeout: mesa ? 45_000 : 30_000 })
  return p
}

export { gameContext, embeddedTab, mesa, state, readings, paint, button, tap, shown, click, key, feedback, capture }
