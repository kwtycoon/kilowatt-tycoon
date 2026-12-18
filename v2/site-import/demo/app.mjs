import { mountSite } from '../client.mjs'
import { opening } from '../../../assets/js/site/opening.js'
import { layouts } from '../../../assets/js/site/projection.js'
import * as mock from './network.mjs'

const gameURL = new URL(__GAME_URL__, location.href)
const el = id => document.getElementById(id)
const dialog = document.querySelector('dialog')
const number = n => n.toLocaleString('en-CA', { maximumFractionDigits: 1 })
const start = Number(sessionStorage.getItem('demoStart')) || Date.now()
sessionStorage.setItem('demoStart', String(start))

async function get(path) {
  const response = await fetch(path)
  if (!response.ok) throw Error('Could not read the location')
  return response.json()
}

const { sites, label, interval } = __ADAPTER__ ? await get('/sites') : mock
const traffic = el('traffic')
if (__ADAPTER__) {
  traffic.closest('label').hidden = true
  document.querySelector('.demo').textContent = label ?? 'CSMS'
  document.querySelector('.clock').lastChild.textContent = 'Read-only API'
} else {
  const level = new URL(location.href).searchParams.get('traffic')
  if ([...traffic.options].some(option => option.value === level)) traffic.value = level
  traffic.onchange = () => {
    const url = new URL(location.href)
    if (traffic.value === 'low') url.searchParams.delete('traffic')
    else url.searchParams.set('traffic', traffic.value)
    history.replaceState(null, '', url)
  }
}

function current(site) {
  if (__ADAPTER__) return get('/observe?site=' + encodeURIComponent(site.id))
  const now = Date.now()
  return { ...mock.observe(site, (now - start) / 1000, now).snapshot, traffic: traffic.value }
}

const photos = Object.fromEntries(layouts.map(s => [s.id, s.photo]))
const rows = sites.map(site => {
  const row = document.createElement('div')
  row.className = 'row columns'
  row.innerHTML = '<div class="identity"><img alt=""><div><strong></strong><small></small></div></div>' +
    '<div class="style"></div><div class="util"><div class="segments"></div><span></span></div>' +
    '<div class="kw"></div><button class="visit">Play <span aria-hidden="true">↗</span></button>'
  row.dataset.id = site.id
  row.querySelector('img').src = new URL('v2/live/locations/' + photos[site.layout] + '.jpg', gameURL)
  row.querySelector('strong').textContent = site.name
  row.querySelector('small').textContent = [site.city, site.id.toUpperCase()].filter(Boolean).join(' · ')
  row.querySelector('.style').textContent = site.style ?? site.layout.replaceAll('-', ' ')
  row.querySelector('button').onclick = () => open(site)
  row.querySelector('button').ariaLabel = 'Play ' + site.name + ' in Kilowatt Tycoon'
  el('locations').append(row)
  el('switch').add(new Option(site.name, site.id))
  return row
})

function counts() {
  const visible = rows.filter(r => !r.hidden)
  const chargers = visible.reduce((sum, r) => sum + r.querySelectorAll('i').length, 0)
  el('empty').hidden = visible.length > 0
  el('summary').textContent = visible.length + ' locations · ' + chargers + ' chargers'
}

document.querySelector('input').oninput = e => {
  const q = e.target.value.toLocaleLowerCase().trim()
  rows.forEach(r => { r.hidden = !r.textContent.toLocaleLowerCase().includes(q) })
  counts()
}

let game
function select(id) {
  const url = new URL(location.href)
  if (id) url.searchParams.set('site', id)
  else url.searchParams.delete('site')
  history.replaceState(null, '', url)
}

function report(event) {
  const notes = el('notes')
  const line = value => {
    const item = document.createElement('li')
    item.textContent = value
    notes.append(item)
  }
  const words = key => key.toLowerCase().replaceAll('_', ' ')
  notes.replaceChildren()
  el('report').open = false
  const outcome = el('outcome')
  if (event.type === 'kwt:error') {
    outcome.textContent = 'Couldn’t open · ' + words(event.code)
    line(event.code + ' ' + event.field)
    el('report').open = true
  } else if (event.type === 'kwt:started') {
    const faults = event.faulted_cabinets
    outcome.textContent = 'At launch · ' + event.cabinets + ' chargers · ' + event.occupied_bays + ' occupied' +
      (faults ? ' · ' + faults + (faults === 1 ? ' fault' : ' faults') : '')
    line(event.restored_sessions + ' sessions restored')
    for (const { uid, fault } of event.positions) {
      if (!fault) continue
      const connector = fault.connector_id ? ' / ' + fault.connector_id : ''
      const lead = fault.game_lead ? ' · lead ' + fault.game_lead : ''
      line(uid + connector + lead + ' · ' + words(fault.type) + (fault.source === 'simulated' ? ' (simulated)' : ''))
    }
    for (const note of event.warnings) line(words(note.code) + ' · ' + note.field)
  } else {
    outcome.textContent = event.type === 'kwt:accepted' ? 'Starting game' : 'Reading location'
  }
}

function open(site) {
  game?.close()
  report({ type: 'kwt:ready' })
  select(site.id)
  el('switch').value = site.id
  const frame = document.createElement('iframe')
  frame.title = site.name + ' · Kilowatt Tycoon'
  frame.allowFullscreen = true
  if (!dialog.open) dialog.showModal()
  game = mountSite(frame, gameURL, () => current(site), report)
  el('frame').replaceChildren(frame)
}

function close() {
  game?.close()
  game = undefined
  select(null)
  dialog.close()
  refresh()
}
el('back').onclick = close
dialog.oncancel = event => { event.preventDefault(); close() }
el('switch').onchange = el('restart').onclick = () => open(sites.find(s => s.id === el('switch').value))

// Only poll the locations list. Once the game is open its own clock runs.
let timer, revision = 0
async function refresh() {
  clearTimeout(timer)
  if (game) return
  const run = ++revision
  await Promise.all(sites.map(async (site, i) => {
    const row = rows[i]
    try {
      const units = opening(await current(site)).rows
      if (run !== revision) return
      const active = units.filter(r => r.status === 'CHARGING')
      const total = active.reduce((sum, v) => sum + v.kw, 0)
      row.querySelector('.kw').textContent = active.some(v => v.kw == null) ? '—' : number(total) + ' kW'
      row.querySelector('.util span').textContent = active.length + ' / ' + units.length
      row.querySelector('.segments').replaceChildren(...units.map(unit => {
        const bar = document.createElement('i')
        bar.title = unit.uid
        bar.dataset.status = unit.status
        return bar
      }))
      row.querySelector('button').disabled = false
    } catch {
      if (run !== revision) return
      row.querySelector('.kw').textContent = '—'
      row.querySelector('.util span').textContent = 'Unavailable'
      row.querySelector('.segments').replaceChildren()
      row.querySelector('button').disabled = true
    }
  }))
  if (run === revision && !game) {
    counts()
    timer = setTimeout(refresh, interval)
  }
}

const selected = sites.find(site => site.id === new URL(location.href).searchParams.get('site'))
if (selected) open(selected)
else refresh()
