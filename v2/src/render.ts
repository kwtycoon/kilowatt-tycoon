import type { Bay } from './sim'
import type layout from './layout.json'

export type Layout = typeof layout
export type Slot = Layout['bays'][number]
type Context = CanvasRenderingContext2D
type Sheet = HTMLImageElement

export async function loadArt() {
  const [site, night, cars, chargers, crew] = await Promise.all(['site','night','cars','chargers','crew'].map(async name => {
    const img = new Image()
    img.src = `./art/${name}.webp`
    await img.decode()
    return img
  }))
  return { site, night, cars, chargers, crew }
}

function sprite(ctx: Context, image: Sheet, rect: number[], x: number, y: number, width: number, height: number) {
  const [sx, sy, sw, sh] = rect
  ctx.drawImage(image, sx, sy, sw, sh, x - width / 2, y - height, width, height)
}

function shadow(ctx: Context, x: number, y: number, width: number, height: number, color: string) {
  ctx.save()
  ctx.translate(x, y)
  ctx.rotate(-.13)
  ctx.scale(width, height)
  const g = ctx.createRadialGradient(0, 0, .18, 0, 0, 1)
  g.addColorStop(0, color)
  g.addColorStop(1, 'transparent')
  ctx.fillStyle = g
  ctx.fillRect(-1, -1, 2, 2)
  ctx.restore()
}

function bollard(ctx: Context, x: number, y: number) {
  shadow(ctx, x + 5, y, 20, 6, '#170e0cba')
  const g = ctx.createLinearGradient(x - 7, y, x + 7, y)
  g.addColorStop(0, '#bd6a07')
  g.addColorStop(.23, '#ffdd76')
  g.addColorStop(.4, '#fbad17')
  g.addColorStop(.92, '#995511')
  g.addColorStop(1, '#e49124')
  ctx.fillStyle = g
  ctx.beginPath()
  ctx.roundRect(x - 6, y - 77, 12, 77, 4)
  ctx.roundRect(x - 10, y - 3, 20, 5, 2)
  ctx.fill()
  ctx.fillStyle = '#ffdf83'
  ctx.beginPath()
  ctx.ellipse(x, y - 75, 5.8, 2.2, 0, 0, Math.PI * 2)
  ctx.fill()
}

const lights = {
  available: '#5effae', charging: '#53a2ff', fault: '#ff2321',
  rebooting: '#ffc529', repairing: '#ffc529', empty: '#fafafa',
}
const label = (n: number) => String(n).padStart(2, '0')
const carOrder = [0, 1, 2, 3, 4, 0, 1, 2, 3, 5]

export function drawPlaza(ctx: Context, art: Awaited<ReturnType<typeof loadArt>>, data: Layout,
  bays: Bay[], selected: number | null, hover: number | null, building: boolean, tuning: boolean) {
  ctx.clearRect(0, 0, data.width, data.height)
  // Draw by depth. The cars sit in front of the canopy row and behind the near row.
  const order = [...data.bays].sort((a,b) => a.y - b.y)
  for (const back of [true, false]) {
    const row = order.filter(s => (s.id > 4) === back)
    const cars = () => {
      for (const { carX: x, carY: y, carWidth: w, id } of row) {
        const vehicle = bays[id - 1].vehicle
        if (vehicle == null) continue
        const rect = data.cars[carOrder[vehicle % carOrder.length]]
        const h = w * rect[3] / rect[2]
        shadow(ctx, x + 10, y - h * .17, w * .63, h * .3, '#1c0f0dfa')
        shadow(ctx, x + w * .25, y + 1, w * .3, h * .16, '#ff442f57')
        sprite(ctx, art.cars, rect, x, y, w, h)
      }
    }
    if (!back) cars()
    for (const s of row) {
      const b = bays[s.id - 1]
      const active = selected === s.id
      const highlight = active || hover === s.id
      ctx.save()
      ctx.translate(s.x, s.y)
      ctx.scale(s.scale, s.scale)
      if (b.model === 0) {
        // A vacant footing doubles as the Build affordance.
        ctx.beginPath()
        ctx.arc(0, -145, 27, 0, 2 * Math.PI)
        ctx.fillStyle = building || highlight ? '#ffca20' : '#161719d9'
        ctx.fill()
        ctx.lineWidth = 2
        ctx.strokeStyle = '#fff7dfc9'
        ctx.stroke()
        ctx.fillStyle = building || highlight ? '#171614' : '#fff'
        ctx.fillRect(-12, -147, 24, 4)
        ctx.fillRect(-2, -157, 4, 24)
      } else {
        const { rect, height: h, led } = data.chargers[b.model - 1]
        const w = rect[2] / rect[3] * h
        const color = lights[b.status]
        shadow(ctx, 10, -5, w * .9, 25, '#1d110ef5')
        shadow(ctx, 12, 26, w * .55, 36, color + '41')
        bollard(ctx, w / 2 + 15, -3)
        if (highlight) {
          ctx.save()
          ctx.shadowColor = active ? '#ffbf00' : '#fff'
          ctx.shadowBlur = 8
          ctx.strokeStyle = active ? '#ffdb43' : '#ffecc1'
          ctx.lineWidth = 3.4
          ctx.beginPath()
          ctx.roundRect(-w / 2 - 1, -h - 2, w + 2, h + 4, 13)
          ctx.stroke()
          ctx.stroke()
          ctx.restore()
        }
        sprite(ctx, art.chargers, rect, 0, 0, w, h)
        const x = (led[0] - .5) * w, y = (led[1] - 1) * h, bar = led[2] * w
        ctx.save()
        ctx.translate(x, y)
        ctx.rotate(-.09)
        ctx.shadowColor = color
        ctx.shadowBlur = 9
        ctx.strokeStyle = color
        ctx.lineCap = 'round'
        ctx.lineWidth = 5
        ctx.beginPath()
        ctx.moveTo(-bar / 2, 0)
        ctx.lineTo(bar / 2, 0)
        ctx.stroke()
        ctx.strokeStyle = '#fff'
        ctx.lineWidth = 2
        ctx.stroke()
        ctx.restore()
        ctx.fillStyle = '#342320'
        ctx.font = b.model === 1 ? 'bold 9px Arial' : 'bold 13px Arial'
        ctx.textAlign = 'right'
        if (b.model > 1) ctx.fillText(label(b.id), x + bar * .77, y - (b.model === 2 ? 14 : 20))
        if (b.status === 'fault') {
          ctx.translate(0, -h - 26)
          ctx.shadowColor = '#ff3217'
          ctx.shadowBlur = 12
          ctx.fillStyle = '#cf211a'
          ctx.strokeStyle = '#fff'
          ctx.lineJoin = 'round'
          ctx.lineWidth = 3
          ctx.beginPath()
          ctx.moveTo(0, -20)
          ctx.lineTo(22, 17)
          ctx.lineTo(-22, 17)
          ctx.closePath()
          ctx.fill()
          ctx.stroke()
          ctx.fillStyle = '#fff'
          ctx.font = 'bold 25px Arial'
          ctx.textAlign = 'center'
          ctx.fillText('!', 0, 12)
        }
      }
      ctx.restore()
    }
    if (back) cars()
    for (const s of row) {
      const b = bays[s.id - 1]
      if (b.vehicle !== null && (b.status === 'charging' || b.status === 'fault')) {
        // Cable sag follows the distance from pedestal to the vehicle inlet.
        const startX = s.x + (back ? 34 : -34) * s.scale
        const startY = s.y - data.chargers[b.model - 1].height * s.scale * .59
        const endX = s.carX + s.carWidth * (back ? -.07 : .46)
        const endY = s.carY - s.carWidth * (back ? .34 : .277)
        ctx.save()
        ctx.lineCap = 'round'
        ctx.beginPath()
        ctx.moveTo(startX, startY)
        ctx.bezierCurveTo(startX, s.y + 3, endX, s.carY - 4, endX, endY)
        ctx.strokeStyle = '#171517'
        ctx.lineWidth = 6 * s.scale
        ctx.stroke()
        ctx.lineWidth = 1.3 * s.scale
        ctx.strokeStyle = '#685852'
        ctx.stroke()
        ctx.fillStyle = '#19171a'
        ctx.beginPath()
        ctx.ellipse(endX, endY, 7 * s.scale, 6 * s.scale, -.2, 0, Math.PI * 2)
        ctx.fill()
        ctx.restore()
      }
      const service = b.status === 'repairing'
      if (service || (b.vehicle !== null && b.fault)) {
        const person = data.crew[service ? 1 : [0, 2, 3][(b.id - 1) % 3]]
        const h = s.scale * 178, w = h * person[2] / person[3]
        const x = s.x - (back ? 57 : 77) * s.scale
        const y = s.y + (back ? 100 : 31) * s.scale
        shadow(ctx, x + 8, y - 4, w * .83, h * .09, '#281412dc')
        sprite(ctx, art.crew, person, x, y, w, h)
      }
    }
  }
  if (tuning) {
    for (const s of order) {
      for (const [x,y,color] of [[s.x,s.y,'#ffec30'],[s.carX,s.carY,'#66ebff']] as const) {
        ctx.fillStyle = color
        ctx.fillRect(x - 12, y - 1, 24, 2)
        ctx.fillRect(x - 1, y - 12, 2, 24)
      }
    }
  }
}
