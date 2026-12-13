import './world.css'
import init, { Simulation } from '../pkg/sim.js'
import { createHud } from './hud'
import { createCamera } from './camera'
import { drawPlaza, loadArt } from './render'
import type { Snapshot } from './sim'
import layout from './layout.json'

const storageKey = 'kwtycoon.quick-charge.v2'
const query = new URLSearchParams(location.search)
const capture = query.get('capture') === '1'
const tuning = import.meta.env.DEV && query.get('tune') === '1'
const persist = !capture && !tuning
const loading = document.getElementById('loading')!

async function start() {
  const [art] = await Promise.all([loadArt(), init()])
  const data = layout
  const scene = document.getElementById('scene')!
  const world = document.getElementById('world')!
  art.night.className = 'evening'
  art.night.alt = ''
  world.prepend(art.night)
  const canvas = world.querySelector('canvas')!
  const ctx = canvas.getContext('2d')!
  const camera = createCamera(scene, world, data.width, data.height)
  world.style.width = data.width + 'px'
  world.style.height = data.height + 'px'
  // Render into a fixed canvas, then use the compositor to pan and zoom it.
  const density = Math.min(devicePixelRatio, 2)
  canvas.width = data.width * density
  canvas.height = data.height * density
  ctx.scale(density, density)
  ctx.imageSmoothingQuality = 'high'

  let sim: Simulation
  let saveIssue = ''
  try {
    const save = persist && localStorage.getItem(storageKey)
    sim = save ? Simulation.restore(save) : new Simulation()
  } catch {
    sim = new Simulation()
    saveIssue = 'Could not load progress. Opened a fresh station.'
  }

  if (capture) sim.tick(Math.min(720, Math.max(0, Number(query.get('at')) || 0)))
  function snapshot(): Snapshot { return JSON.parse(sim.snapshot()) }
  let state = snapshot()
  let selected: number | null = state.bays.find(b => b.fault)?.id ?? null
  let hover: number | null = null
  let speed = tuning ? 0 : 1
  let resumeSpeed = 1
  let lastSave = performance.now()
  let last = lastSave
  let dirty = true
  let previousLayout = ''
  let frozen = capture
  let tune: ((id: number) => void) | undefined

  function save() {
    if (!persist) return
    lastSave = performance.now()
    try { localStorage.setItem(storageKey, sim.save()) }
    catch {
      if (!saveIssue) hud.toast('Local storage is unavailable. Progress will last for this visit.')
      saveIssue = 'No storage'
    }
  }
  function position(id: number) {
    const s = data.bays[id - 1]
    const model = data.chargers[state.bays[id - 1].model - 1]
    const h = model ? model.height * s.scale : 92
    const w = model ? model.rect[2] / model.rect[3] * h : 62
    return { x: s.x, y: s.y - (model ? h / 2 : 145 * s.scale), w, h }
  }
  function select(id: number | null) {
    selected = id
    if (id !== null) {
      tune?.(id)
      const p = position(id)
      const { x, y } = camera.project(p)
      if (x < 70 || y < 130 || x > innerWidth - 70 || y > innerHeight - 120) camera.focus(p)
    }
  }
  function setSpeed(next: number) {
    frozen = false
    last = performance.now()
    speed = next
    if (next > 0) resumeSpeed = next
  }
  function resetCamera() { camera.reset(position(selected ?? 4)) }
  const hud = createHud(document.getElementById('hud')!, {
    select, setSpeed,
    action(kind, id, value) {
      const error = sim.action(kind, id, value)
      if (!error) {
        state = snapshot()
        save()
      }
      return error
    },
    reset() {
      sim.free()
      sim = new Simulation()
      state = snapshot()
      setSpeed(1)
      select(4)
      resetCamera()
      save()
    },
  })
  if (saveIssue) hud.toast(saveIssue)
  const targets = state.bays.map(({ id }) => {
    const button = document.createElement('button')
    button.dataset.bay = String(id)
    button.onclick = e => {
      e.stopPropagation()
      hud.close()
      select(id)
    }
    button.onpointerenter = e => { if (e.pointerType === 'mouse') hover = id }
    button.onpointerleave = () => { hover = null }
    button.onfocus = () => {
      if (button.matches(':focus-visible')) camera.focus(position(id))
    }
    world.append(button)
    return button
  })
  scene.addEventListener('click', () => { hud.close(); select(null) })
  window.addEventListener('resize', resetCamera)
  window.addEventListener('keydown', e => {
    if (e.defaultPrevented || e.metaKey || e.altKey || e.ctrlKey || e.target instanceof HTMLInputElement) return
    switch (e.code) {
      case 'Digit0': resetCamera(); break
      case 'Equal': case 'Minus':
        camera.zoom(e.code === 'Equal' ? 1.2 : 1/1.2, innerWidth / 2, innerHeight / 2)
        break
      case 'Digit1': setSpeed(1); break
      case 'Digit2': setSpeed(4); break
      case 'Space':
        if (e.target instanceof HTMLButtonElement && e.target.matches(':focus-visible')) return
        if (!e.repeat) setSpeed(speed ? 0 : resumeSpeed)
        break
      default: return
    }
    e.preventDefault()
  })
  document.addEventListener('visibilitychange', () => {
    last = performance.now()
    if (document.hidden) save()
  })
  window.addEventListener('pagehide', save)

  let lastMinute = -1
  function render() {
    if (state.minute !== lastMinute) {
      lastMinute = state.minute
      const night = Math.max(0, Math.min(1, (Math.abs(lastMinute - 720) - 360) / 75))
      world.style.setProperty('--night', String(night))
    }
    const key = [selected, hover, hud.building, ...state.bays.map(b => [b.model, b.vehicle, b.status].join('/'))].join(',')
    if (dirty || previousLayout !== key) {
      previousLayout = key
      dirty = false
      drawPlaza(ctx, art, data, state.bays, selected, hover, hud.building, tuning)
      for (const [i, button] of targets.entries()) {
        const bay = state.bays[i]
        const {x, y, w, h} = position(bay.id)
        const extra = bay.status === 'fault' ? 55 * data.bays[i].scale : 0
        const width = Math.max(65, w + 12)
        button.style.cssText = `left:${x-width/2}px;top:${y-h/2-extra}px;width:${width}px;height:${h+extra}px`
        button.ariaLabel = `Bay ${String(bay.id).padStart(2, '0')}, ${state.models[bay.model].name}, ${bay.status}`
        button.ariaPressed = String(selected === bay.id)
      }
    }
    const p = selected === null ? null : position(selected)
    const anchor = p && camera.project({x: p.x + p.w * .45, y: p.y})
    if (anchor && (anchor.x < -20 || anchor.x > innerWidth + 20 ||
      anchor.y < -20 || anchor.y > innerHeight + 20)) select(null)
    hud.update(state, selected, speed, selected === null ? null : anchor)
  }
  if (import.meta.hot) {
    import.meta.hot.accept('./layout.json', module => {
      if (!module) return
      Object.assign(data, module.default)
      dirty = true
    })
    if (tuning) tune = (await import('./tune')).createTuner(data, () => { dirty = true })
  }
  resetCamera()
  render()
  loading.remove()
  document.documentElement.dataset.ready = 'true'
  last = performance.now()
  function frame(now: number) {
    if (!frozen && speed && !document.hidden && now - last >= 50) {
      sim.tick(Math.min(.5, (now - last) / 1000) * speed)
      last = now
      state = snapshot()
      if (now - lastSave > 5000) save()
    }
    render()
    requestAnimationFrame(frame)
  }
  requestAnimationFrame(frame)
}

start().catch(e => {
  loading.textContent = 'Unable to open the station. Refresh to retry.'
  console.error(e)
})
