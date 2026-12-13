import type { Layout } from './render'

// Development-only visual editor. Positions use source pixels regardless of zoom.
export function createTuner(data: Layout, changed: () => void) {
  const root = document.createElement('div')
  root.id = 'tuner'
  const info = document.createElement('div')
  const download = document.createElement('button')
  download.textContent = 'Download layout.json'
  root.append(info, download)
  document.body.append(root)
  let index = 3
  let car = false

  function refresh() {
    const s = data.bays[index]
    info.textContent = [
      'Bay ' + s.id + (car ? ' · vehicle' : ' · charger'),
      car ? `x ${s.carX} y ${s.carY} width ${s.carWidth}` : `x ${s.x} y ${s.y} scale ${s.scale}`,
      'Select a bay · C to switch',
      'Arrows to move · [ ] to resize',
      'Shift for larger steps',
    ].join('\n')
    changed()
  }

  download.onclick = () => {
    const link = document.createElement('a')
    link.download = 'layout.json'
    link.href = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2) + '\n'], { type: 'application/json' }))
    link.click()
    setTimeout(() => URL.revokeObjectURL(link.href), 1000)
  }
  window.addEventListener('keydown', e => {
    if (e.ctrlKey || e.metaKey || e.altKey || e.target instanceof HTMLInputElement) return
    const s = data.bays[index]
    const delta = e.shiftKey ? 10 : 1
    switch (e.code) {
      case 'KeyC': car = !car; break
      case 'ArrowUp': case 'ArrowDown':
        s[car ? 'carY' : 'y'] += e.code === 'ArrowUp' ? -delta : delta
        break
      case 'ArrowLeft': case 'ArrowRight':
        s[car ? 'carX' : 'x'] += e.code === 'ArrowLeft' ? -delta : delta
        break
      case 'BracketLeft': case 'BracketRight': {
        const n = e.code === 'BracketLeft' ? -delta : delta
        if (car) s.carWidth = Math.max(1, s.carWidth + n)
        else s.scale = Math.max(.1, Math.round((s.scale + .01 * n) * 1000) / 1000)
        break
      }
      default: return
    }
    e.preventDefault()
    refresh()
  })
  refresh()
  return (id: number) => { index = id - 1; refresh() }
}
