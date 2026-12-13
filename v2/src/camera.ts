export type Point = { x: number; y: number }

function distance(a: Point, b: Point) {
  return Math.hypot(a.x - b.x, a.y - b.y)
}

// All positions in the layout are in the original art's coordinate system.
export function createCamera(scene: HTMLElement, world: HTMLElement, width: number, height: number) {
  let x = 0, y = 0, scale = 1, min = 1
  const pointers = new Map<number, Point>()
  let moved = false
  function axis(value: number, viewport: number, size: number) {
    const gap = viewport - size * scale
    return gap > 0 ? gap / 2 : Math.max(gap, Math.min(0, value))
  }
  function apply() {
    x = axis(x, innerWidth, width)
    y = axis(y, innerHeight, height)
    world.style.transform = `translate(${x}px,${y}px) scale(${scale})`
  }
  function project(p: Point) {
    return { x: x + p.x * scale, y: y + p.y * scale }
  }
  function focus(p: Point) {
    x = innerWidth / 2 - p.x * scale
    y = innerHeight * .48 - p.y * scale
    apply()
  }
  function reset(p?: Point) {
    min = Math.min(innerHeight / (height * .83), Math.max(innerWidth / width, innerHeight / height))
    scale = min
    x = (innerWidth - width * scale) / 2
    y = (innerHeight - height * scale) / 2
    if (p && innerWidth < innerHeight * 1.25) focus(p)
    else apply()
  }
  function zoom(ratio: number, px: number, py: number) {
    const next = Math.min(3 * min, Math.max(min, scale * ratio))
    x = px - (px - x) * next / scale
    y = py - (py - y) * next / scale
    scale = next
    apply()
  }
  scene.addEventListener('wheel', e => {
    e.preventDefault()
    const delta = e.deltaY * (e.deltaMode === 1 ? 16 : 1)
    zoom(Math.exp(-delta * (e.ctrlKey ? .01 : .0016)), e.clientX, e.clientY)
  }, { passive: false })
  scene.addEventListener('pointerdown', e => {
    if (e.button !== 0) return
    if (!pointers.size) moved = false
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY })
    ;(e.target as Element).setPointerCapture(e.pointerId)
  })
  scene.addEventListener('pointermove', e => {
    const prev = pointers.get(e.pointerId)
    if (!prev) return
    const point = { x: e.clientX, y: e.clientY }
    if (!moved && distance(prev, point) < 5 && pointers.size === 1) return
    moved = true
    scene.dataset.dragging = ''
    const other = [...pointers.values()].find(p => p !== prev)
    pointers.set(e.pointerId, point)
    if (other) zoom(distance(point, other) / Math.max(1, distance(prev, other)), other.x, other.y)
    else {
      x += point.x - prev.x
      y += point.y - prev.y
      apply()
    }
  })
  function release(e: PointerEvent) {
    pointers.delete(e.pointerId)
    if (!pointers.size) delete scene.dataset.dragging
  }
  scene.addEventListener('pointerup', release)
  scene.addEventListener('pointercancel', release)
  scene.addEventListener('click', e => {
    if (moved && e.detail) e.stopPropagation()
  }, true)
  return { reset, project, focus, zoom }
}
