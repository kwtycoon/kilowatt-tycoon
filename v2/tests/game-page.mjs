// Real game controls used by the in-process fixture and the installed host.
import assert from 'node:assert/strict'
import { chromium } from 'playwright'

// Under Xvfb, Mesa can run both full-resolution WebGL views on the CPU.
// Keep the viewports and all interaction and pixel checks identical.
const mesa = process.platform === 'linux' && !!process.env.DISPLAY && process.env.LIBGL_ALWAYS_SOFTWARE === '1'
const state = page => page.evaluate(() => window.__kwtycoon_bridge)

async function launch() {
  return chromium.launch({
    args: ['--enable-webgl', '--mute-audio', '--disable-background-timer-throttling',
      '--disable-renderer-backgrounding', '--disable-backgrounding-occluded-windows',
      ...(process.platform === 'darwin' ? ['--use-gl=angle', '--use-angle=metal', '--enable-gpu']
        : mesa ? ['--use-gl=angle', '--use-angle=gl', '--ignore-gpu-blocklist', '--enable-gpu']
        : ['--enable-unsafe-swiftshader'])],
  })
}

const paint = page => page.evaluate(() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))))
const button = (page, name) => click(page, 'Button_' + name)
const tap = (page, name) => click(page, 'Button_' + name, true)
const shown = (page, name, show = true) => page.waitForFunction(({ name, show }) => {
  const box = window.__kwtycoon_bridge?.elements['Button_' + name]
  return (box?.width > 0) === show
}, { name, show })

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

export { launch, mesa, state, paint, button, tap, shown, click, key, feedback }
