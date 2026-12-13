import {
  ArrowUpCircle, ChartNoAxesColumnIncreasing, ChevronDown, ChevronLeft, ChevronRight,
  CircleHelp, Coins, createElement, FastForward, Hammer, Pause, Play, RotateCw, Star,
  Wallet, Wrench, X, Zap, type IconNode,
} from 'lucide'
import { previewDemand, type Action, type Bay, type Snapshot } from './sim'
import './hud.css'

interface Controls {
  select(id: number | null): void
  setSpeed(speed: number): void
  action(kind: Action, id: number, value: number): string
  reset(): void
}

type Point = { x: number; y: number }
const tools = { Build: Hammer, Power: Zap, Operations: Wrench, Pricing: Coins, Reports: ChartNoAxesColumnIncreasing }
type Menu = keyof typeof tools | 'Site' | 'Help' | 'Restart'
const digits = (n: number) => String(n).padStart(2, '0')
const clock = (minute: number) => digits(Math.floor(minute / 60)) + ':' + digits(minute % 60)
const usd = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 })
const money = (n: number) => usd.format(n)
const power = (n: number) => Math.round(n * 10) / 10 + ' kW'
const percent = (fraction: number) => Math.min(100, Math.round(100 * fraction)) + '%'
const icon = (node: IconNode, solid = false) => createElement(node, {
  'aria-hidden': 'true', 'stroke-width': 2, fill: solid ? 'currentColor' : 'none',
})
const status = (b: Bay) => ({
  fault: b.fault === 'communication' ? 'Communication error' : 'Damaged cable',
  empty: 'Vacant', available: 'Available', charging: 'Charging',
  rebooting: 'Rebooting', repairing: 'Repair in progress',
})[b.status]

function element<K extends keyof HTMLElementTagNameMap>(parent: HTMLElement, tag: K, cls = '', label = '') {
  const el = document.createElement(tag)
  el.className = cls
  el.textContent = label
  parent.append(el)
  return el
}

function button(parent: HTMLElement, label: string, onClick: () => void, glyph?: IconNode, cls = '') {
  const el = element(parent, 'button', cls, label)
  if (glyph) el.prepend(icon(glyph))
  el.addEventListener('click', onClick)
  return el
}

function text(el: Element, value: string) {
  if (el.textContent !== value) el.textContent = value
}

export function createHud(root: HTMLElement, controls: Controls) {
  let menu: Menu | null = null
  let current: Snapshot
  let selected: number | null
  let speed = 1
  let anchor: Point | null
  let report = 0
  let upgradeId: number | null = null
  let viewKey = ''
  let placement = ''
  let timeout: number
  const live: Array<() => void> = []

  root.innerHTML = `
    <header class="kw-top">
      <button class="kw-site kw-glass" aria-expanded="false">
        <img alt="" src="./mark.png"> Quick Charge Express ${icon(ChevronDown).outerHTML}
      </button>
      <div class="kw-totals kw-glass">
        <button title="Cash balance" class="kw-money">${icon(Wallet).outerHTML}<span></span></button>
        <button title="Grid load" class="kw-load">${icon(Zap, true).outerHTML}
          <span><span></span><i class="kw-meter"><i></i></i></span>
        </button>
        <button title="Driver rating" class="kw-rating">${icon(Star, true).outerHTML}<span></span></button>
      </div>
      <div class="kw-clock kw-glass"><span></span><time></time></div>
    </header>
    <nav class="kw-dock kw-glass" aria-label="Station controls"></nav>
    <svg class="kw-line" aria-hidden="true"><polyline/><circle r="6"/></svg>
    <section class="kw-sheet kw-glass" hidden aria-labelledby="kw-title"></section>
    <div class="kw-toast kw-glass" role="status" hidden></div>`
  const get = (selector: string) => root.querySelector<HTMLElement>(selector)!
  const top = get('.kw-top'), dock = get('.kw-dock'), sheet = get('.kw-sheet')
  const site = get('.kw-site'), notice = get('.kw-toast')
  const line = root.querySelector<SVGSVGElement>('.kw-line')!
  const cash = get('.kw-money span'), load = get('.kw-load span span'), meter = get('.kw-meter i')
  const rating = get('.kw-rating span'), day = get('.kw-clock span'), time = get('time')
  const times = ([
    [0, 'Pause', Pause], [1, 'Play', Play], [4, 'Fast forward', FastForward],
  ] as const).map(([value, title, glyph]) => {
    const b = button(get('.kw-clock'), '', () => controls.setSpeed(value))
    b.setAttribute('aria-label', title)
    b.title = value === 4 ? 'Fast forward (4×)' : title
    b.append(icon(glyph, true))
    return { value, b }
  })
  const tabs = (Object.keys(tools) as (keyof typeof tools)[]).map(name => {
    const b = button(dock, name, () => toggle(name))
    b.prepend(icon(tools[name], ['Build', 'Power', 'Operations'].includes(name)))
    return { name, b }
  })
  site.onclick = () => toggle('Site')
  get('.kw-money').onclick = () => toggle('Reports')
  get('.kw-rating').onclick = () => toggle('Site')
  get('.kw-load').onclick = () => toggle('Power')

  function toast(message: string) {
    clearTimeout(timeout)
    notice.hidden = false
    notice.textContent = message
    timeout = window.setTimeout(() => { notice.hidden = true }, 3200)
  }

  function open(next: Menu | null) {
    menu = next
    report = 0
    upgradeId = null
    paint()
  }
  function toggle(next: Menu) { open(next === menu ? null : next) }
  function close() { open(null) }
  function dismiss() {
    if (!menu && !upgradeId) controls.select(null)
    close()
  }
  function choose(id: number, upgrade: boolean) {
    controls.select(id)
    menu = null
    upgradeId = upgrade ? id : null
    if (selected === id) paint()
  }
  function act(kind: Action, id: number, value: number, success: string) {
    const error = controls.action(kind, id, value)
    if (error) return toast(error)
    upgradeId = null
    toast(success)
  }
  window.addEventListener('keydown', e => {
    if (e.key === 'Escape' && !e.defaultPrevented) dismiss()
  })

  // Keep the current controls mounted through ticks so dragging sliders, scrolling and focus survive.
  function stat(label: string, read: () => string) {
    const row = element(sheet, 'div', 'kw-row')
    element(row, 'span', '', label)
    const value = element(row, 'strong')
    live.push(() => text(value, read()))
    return value
  }
  function bar(read: () => number) {
    const fill = element(element(sheet, 'div', 'kw-meter'), 'i')
    live.push(() => { fill.style.width = percent(read()) })
  }
  function goal() {
    const reward = stat(current.goal.title, () => (current.goal.complete ? 'Earned ' : '+') + money(current.goal.reward))
    reward.className = 'kw-accent'
    bar(() => current.goal.current / current.goal.target)
    stat('Goal progress', () => current.goal.current + ' / ' + current.goal.target)
  }
  function heading(title: string) {
    const h = element(sheet, 'div', 'kw-heading')
    element(h, 'h2', '', title).id = 'kw-title'
    button(h, '', dismiss, X).setAttribute('aria-label', 'Close')
  }

  function bayList(build: boolean) {
    heading(build ? 'Build & upgrade' : 'Operations')
    if (build) element(sheet, 'p', '', 'Choose a vacant bay to install a charger or an idle one to upgrade.')
    else stat('Drivers in line', () => String(current.queue))
    current.bays.forEach((bay, index) => {
      const row = button(sheet, '', () => choose(bay.id, build && !!current.bays[index].model), undefined, 'kw-choice')
      const name = element(row, 'span')
      const detail = element(row, 'span')
      row.append(icon(ChevronRight))
      live.push(() => {
        const b = current.bays[index]
        const empty = b.status === 'empty'
        const upgrade = b.status === 'available' && b.model < current.models.length - 1
        row.disabled = build && !empty && !upgrade
        const title = (empty ? 'Bay ' : 'Charger ') + digits(b.id)
        const hint = empty ? 'Install' : upgrade ? 'Upgrade' : b.status === 'available' ? 'Max level' : status(b)
        text(name, title)
        text(detail, build ? hint : b.status === 'charging' ? power(b.power) : status(b))
        detail.dataset.status = b.status
        if (build && !row.disabled) row.setAttribute('aria-label', (empty ? 'Build in bay ' : 'Upgrade charger ') + digits(b.id))
        else row.removeAttribute('aria-label')
      })
    })
    if (!build) {
      element(sheet, 'hr')
      element(sheet, 'strong', '', 'Recent activity')
      const entries = Array.from({ length: 3 }, () => element(sheet, 'p'))
      live.push(() => entries.forEach((entry, index) => {
        const event = current.events[index]
        entry.hidden = !event
        if (event) text(entry, clock(event.minute) + ' · ' + (event.bay ? 'Bay ' + digits(event.bay) + ' · ' : '') + event.text)
      }))
    }
  }

  function purchase(b: Bay) {
    const building = !b.model
    const model = current.models[b.model]
    heading((building ? 'Build in bay ' : 'Upgrade charger ') + digits(b.id))
    if (!building) element(sheet, 'p', '', model.name + ' trade-in credit of ' + money(model.cost) + ' included.')
    current.models.forEach((option, index) => {
      if (index <= b.model) return
      const cost = option.cost - model.cost
      const row = button(sheet, '', () => act(building ? 'build' : 'upgrade', b.id, index,
        option.name + ' installed in bay ' + digits(b.id)), undefined, 'kw-choice')
      const title = option.name + (index === 1 ? ' · ' + option.power + ' kW' : ' kW')
      element(row, 'span', '', title)
      element(row, 'strong', 'kw-accent', money(cost))
      row.setAttribute('aria-label', (building ? 'Install ' : 'Upgrade to ') + title + ' for ' + money(cost))
      live.push(() => {
        row.disabled = current.cash < cost
        row.title = row.disabled ? 'Insufficient funds' : ''
      })
    })
  }

  function charger(b: Bay) {
    if (!b.model || b.id === upgradeId) return purchase(b)
    const bay = () => current.bays.find(item => item.id === b.id)!
    const model = current.models[b.model]
    heading('Charger ' + digits(b.id))
    const condition = element(sheet, 'div', 'kw-status', status(b))
    condition.dataset.status = b.status
    if (b.status === 'fault') {
      if (b.fault === 'communication') {
        button(sheet, 'Soft reboot', () => act('reboot', b.id, 0, 'Reboot started'), RotateCw, 'kw-primary')
      } else {
        const repair = button(sheet, '', () => act('repair', b.id, 0, 'Technician dispatched'), Wrench, 'kw-primary')
        const label = element(repair, 'span')
        live.push(() => {
          const busy = current.bays.some(x => x.status === 'repairing')
          repair.disabled = busy || current.cash < current.repairCost
          text(label, busy ? 'Technician busy' : 'Repair · ' + money(current.repairCost))
        })
      }
    } else if (b.status === 'available') {
      stat('Capacity', () => model.power + ' kW')
      stat('Sessions today', () => String(bay().sessions))
      if (b.model < current.models.length - 1) {
        button(sheet, 'Upgrade', () => { upgradeId = b.id; paint() }, ArrowUpCircle, 'kw-primary')
      }
    } else {
      bar(() => bay().progress)
      if (b.status === 'charging') {
        stat('Charging rate', () => power(bay().power))
        stat('Delivered', () => bay().energy.toFixed(1) + ' kWh')
      }
      stat('Time remaining', () => Math.ceil(bay().remaining) + ' min')
    }
  }

  function adjust(pricing: boolean) {
    heading(pricing ? 'Pricing' : 'Power')
    if (pricing) stat('Current rate', () => '$' + current.price.toFixed(2) + ' / kWh')
    else {
      stat('Site load', () => power(current.load) + ' of ' + current.limit + ' kW')
      bar(() => current.load / current.limit)
    }
    const title = pricing ? 'Price per kWh' : 'Power limit'
    const format = (v: number) => pricing ? '$' + v.toFixed(2) : power(v)
    const input = document.createElement('input')
    input.type = 'range'
    input.min = pricing ? '0.20' : '100'
    input.max = pricing ? '0.90' : String(current.capacity)
    input.step = pricing ? '0.01' : '10'
    input.value = String(pricing ? current.price : current.limit)
    input.setAttribute('aria-label', title)
    stat(title, () => format(input.valueAsNumber)).className = 'kw-accent'
    sheet.append(input)
    if (pricing) {
      stat('Expected arrivals', () => previewDemand(current, input.valueAsNumber) + ' per hour')
    } else {
      stat('Peak today (15 min)', () => power(current.reports[0].peak))
      stat('Demand fee today', () => money(current.reports[0].demandFee))
    }
    element(sheet, 'p', '', pricing ? 'Only new sessions use this rate. Higher prices attract fewer drivers.'
      : 'Active chargers share this limit. Each kW of daily peak above ' + power(current.allowance) + ' costs ' + money(current.peakRate) + '.')
    const apply = button(sheet, pricing ? 'Apply price' : 'Apply limit', () => {
      const value = input.valueAsNumber
      act(pricing ? 'price' : 'limit', 0, value, (pricing ? 'Price set to ' : 'Limit set to ') + format(value))
    }, undefined, 'kw-primary')
    live.push(() => {
      apply.disabled = input.valueAsNumber === (pricing ? current.price : current.limit)
    })
    input.oninput = () => live.forEach(render => render())
  }

  function reports() {
    heading('Reports')
    const selectedReport = () => current.reports[report]
    const pager = element(sheet, 'div', 'kw-row')
    const older = button(pager, '', () => { report++; paint() }, ChevronLeft)
    older.setAttribute('aria-label', 'Previous day')
    const title = element(pager, 'strong')
    const newer = button(pager, '', () => { report--; paint() }, ChevronRight)
    newer.setAttribute('aria-label', 'Next day')
    live.push(() => {
      older.disabled = report === current.reports.length - 1
      newer.disabled = report === 0
      text(title, 'Day ' + selectedReport().day + (report === 0 ? ' · Today' : ''))
    })
    stat('Sessions', () => String(selectedReport().sessions))
    stat('Drivers lost', () => String(selectedReport().lost))
    stat('Energy sold', () => Math.round(selectedReport().energy) + ' kWh')
    stat('Peak load (15 min)', () => power(selectedReport().peak))
    element(sheet, 'hr')
    stat('Revenue', () => money(selectedReport().revenue))
    stat('Bonuses', () => money(selectedReport().bonus))
    stat('Energy & repairs', () => money(selectedReport().costs - selectedReport().demandFee))
    stat('Demand fee', () => money(selectedReport().demandFee))
    stat('Operating profit', () => money(selectedReport().profit)).className = 'kw-accent'
    stat('Equipment purchases', () => money(selectedReport().investment))
    if (!report) {
      element(sheet, 'hr')
      goal()
    }
  }

  function contents(bay?: Bay) {
    switch (menu) {
      case 'Build': return bayList(true)
      case 'Operations': return bayList(false)
      case 'Power': return adjust(false)
      case 'Pricing': return adjust(true)
      case 'Reports': return reports()
      case 'Site':
        heading('Quick Charge Express')
        goal()
        element(sheet, 'hr')
        stat('Drivers in line', () => String(current.queue))
        stat('Driver rating', () => current.rating.toFixed(1) + ' / 5')
        button(sheet, 'How to play', () => open('Help'), CircleHelp, 'kw-choice')
        button(sheet, 'Restart site', () => open('Restart'), RotateCw, 'kw-choice')
        break
      case 'Help':
        heading('How to play')
        goal()
        element(sheet, 'p', '', 'Select a charger to inspect it. Reboot communication faults and send a technician for damaged cables.')
        element(sheet, 'p', '', 'Build in vacant bays or upgrade idle chargers. Use pricing and power limits to balance wait times against profit.')
        element(sheet, 'p', '', 'Drag to pan, scroll or pinch to zoom. Press 0 to reset the view. Space pauses or resumes. Use 1 for normal speed or 2 for 4× speed.')
        button(sheet, 'Got it', close, undefined, 'kw-primary')
        break
      case 'Restart':
        heading('Restart this site?')
        element(sheet, 'p', '', 'Return to day 18 and erase your current station progress.')
        button(sheet, 'Confirm restart', () => {
          controls.reset()
          close()
          toast('Station restarted')
        }, RotateCw, 'kw-primary')
        button(sheet, 'Cancel', () => open('Site'), undefined, 'kw-choice')
        break
      case null:
        if (bay) charger(bay)
    }
  }

  // Place the action card alongside the charger. In cramped views use the room above or below.
  function position(point: Point) {
    const key = [innerWidth, innerHeight, point.x, point.y].join()
    if (placement === key) return
    placement = key
    const gap = Math.min(130, innerWidth * .08), edge = 12
    const upper = top.getBoundingClientRect().bottom + edge
    const lower = dock.getBoundingClientRect().top - edge
    const width = sheet.offsetWidth, height = sheet.offsetHeight
    const maxX = innerWidth - width - edge, maxY = lower - height
    let left = Math.min(point.x + gap, maxX), y = point.y - height * .28
    // The anchor sits on the right edge, so a card to the left needs extra clearance.
    if (left - point.x < gap / 2) left = point.x - Math.max(gap, innerHeight * .13) - width
    const stacked = left < edge
    if (stacked) {
      left = (innerWidth - width) / 2
      // Leave room for the triangular fault marker and the face of the charger.
      const clearance = Math.max(96, innerHeight * .18)
      y = point.y < (lower + upper) / 2 ? point.y + clearance : point.y - height - clearance
    }
    y = Math.max(upper, Math.min(y, maxY))
    sheet.style.left = left + 'px'
    sheet.style.top = y + 'px'
    const endX = stacked ? Math.min(left + width - 20, Math.max(left + 20, point.x)) :
      left + (left < point.x ? width : 0)
    const endY = stacked ? y + (y < point.y ? height : 0) : y + height / 2
    const elbow = stacked ? [endX, (endY + point.y) / 2] : [endX + (point.x - endX) * .24, endY]
    line.querySelector('polyline')!.setAttribute('points', [point.x, point.y, ...elbow, endX, endY].join(' '))
    const dot = line.querySelector('circle')!
    dot.setAttribute('cx', String(point.x))
    dot.setAttribute('cy', String(point.y))
  }

  function paint() {
    if (!current) return
    const b = current.bays.find(b => b.id === selected)
    const context = !menu && !!b && !!anchor
    const key = menu ? [menu, report].join() : context ? [b.id, b.status, b.model, b.fault, upgradeId].join() : 'closed'
    if (viewKey !== key) {
      viewKey = key
      placement = ''
      live.length = 0
      sheet.replaceChildren()
      sheet.removeAttribute('style')
      sheet.dataset.kind = !menu ? 'context' : ['Site', 'Restart', 'Help'].includes(menu) ? 'site' : 'tools'
      if (menu || context) contents(b)
      sheet.scrollTop = 0
      sheet.hidden = !menu && !context
      site.setAttribute('aria-expanded', String(sheet.dataset.kind === 'site'))
      const active = menu ?? ((b?.status === 'empty' || upgradeId) ? 'Build' : 'Operations')
      for (const tab of tabs) tab.b.setAttribute('aria-pressed', String(active === tab.name))
    }
    line.style.display = context && anchor && anchor.x >= 0 && anchor.x <= innerWidth &&
      anchor.y >= 0 && anchor.y <= innerHeight ? '' : 'none'
    live.forEach(render => render())
    if (context && anchor) position(anchor)
  }

  function update(state: Snapshot, id: number | null, rate: number, position: Point | null) {
    if (current === state && selected === id && speed === rate &&
      anchor?.x === position?.x && anchor?.y === position?.y) return
    // Compare advancing snapshots only. Restarting the scenario should not reannounce its fault.
    if (current && (state.day > current.day || state.day === current.day && state.minute >= current.minute)) {
      const fault = state.bays.find((b, i) => b.status === 'fault' && current.bays[i].status !== 'fault')
      const fixed = state.bays.find((b, i) => current.bays[i].fault && !b.fault)
      if (fixed) toast('Charger ' + digits(fixed.id) + ' back online')
      if (!current.reports[0].demandFee && state.reports[0].demandFee) {
        toast('Peak above ' + power(state.allowance) + ' · ' + money(state.peakRate) + ' per extra kW')
      }
      if (fault) toast('Charger ' + digits(fault.id) + ' · ' + status(fault))
      if (!current.goal.complete && state.goal.complete) toast(state.goal.title + ' complete · +' + money(state.goal.reward))
      if (state.day > current.day) toast('Day ' + state.day + ' · Yesterday’s results are in Reports')
    }
    if (upgradeId !== id || state.bays.find(b => b.id === id)?.status !== 'available') upgradeId = null
    current = state
    selected = id
    speed = rate
    anchor = position
    text(cash, money(state.cash))
    text(load, Math.round(state.load) + ' / ' + state.capacity + ' kVA')
    meter.style.width = percent(state.load / state.capacity)
    text(rating, state.rating.toFixed(1))
    text(day, 'Day ' + state.day)
    text(time, clock(state.minute))
    for (const slot of times) slot.b.setAttribute('aria-pressed', String(speed === slot.value))
    paint()
  }
  window.addEventListener('resize', paint)
  return { update, toast, close, get building() { return menu === 'Build' } }
}
