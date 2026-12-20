// Self-contained browser artifact. Keep approval separate from capture:
// a comparison must never rewrite an earlier build's reference images.
import assert from 'node:assert/strict'
import { copyFile, mkdir, readFile, realpath, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import sharp from 'sharp'

async function pixels(file, width, height) {
  const { data, info } = await sharp(file).removeAlpha().toColourspace('srgb')
    .raw().toBuffer({ resolveWithObject: true })
  assert.deepEqual([info.width, info.height, info.channels], [width, height, 3], file)
  return data
}

async function difference(actual, expected, dest, { width, height }) {
  const data = await pixels(actual, width, height)
  const prior = await pixels(expected, width, height)
  let changed = 0
  let left = width, top = height, right = -1, bottom = -1
  for (let i = 0; i < data.length; i += 3) {
    let delta = 0
    for (let c = i; c < i + 3; c++) {
      delta = Math.max(delta, Math.abs(data[c] - prior[c]))
    }
    if (delta) {
      changed++
      const x = (i / 3) % width
      const y = Math.floor(i / 3 / width)
      left = Math.min(x, left)
      top = Math.min(y, top)
      right = Math.max(x, right)
      bottom = Math.max(y, bottom)
    }
    data[i] = Math.min(255, 4 * delta)
    data[i + 1] = delta
    data[i + 2] = 0
  }
  await sharp(data, { raw: { width, height, channels: 3 } }).png().toFile(dest)
  // Even a one-pixel change fails the review. Locating the difference
  // helps distinguish a moving character from a missing price or icon.
  const bounds = changed ? { x: left, y: top, width: right - left + 1, height: bottom - top + 1 } : null
  return { changed, bounds }
}

const escape = value => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
const image = file => '<a href="' + file + '"><img loading="lazy" src="' + file + '" alt="' + file + '"></a>'

// Resolve symlinks before the first screenshot. A mistaken reference
// to this run must fail before the first expected image can be replaced.
export async function prepareReview(out, reference) {
  await mkdir(out, { recursive: true })
  if (reference) {
    assert.notEqual(await realpath(out), await realpath(reference), 'Choose a previous run as the reference')
  }
}

// An archived run needs a fresh copy of each image in the new report.
// During a browser test the screenshots are already in the output folder.
export async function writeReview(out, report, baseline, source = out) {
  const { engine, version, captures, deviceScaleFactor } = report
  assert.ok(captures.length, 'Empty HUD review')
  assert.equal(new Set(captures.map(c => c.name)).size, captures.length, 'Duplicate HUD screen')
  if (baseline) {
    const prior = JSON.parse(await readFile(join(baseline, 'captures.json'), 'utf8'))
    assert.equal(prior.engine, engine, 'Reference browser')
    assert.equal(prior.deviceScaleFactor, deviceScaleFactor, 'Reference display scale')
    assert.deepEqual(prior.captures.map(c => c.name).sort(), captures.map(c => c.name).sort(), 'Reference screens')
    for (const dir of ['expected', 'diff']) await mkdir(join(out, dir), { recursive: true })
    await copyFile(join(baseline, 'captures.json'), join(out, 'expected', 'captures.json'))
  }
  const rows = new Map()
  const changes = []
  for (const shot of captures) {
    const { name, panel, width, height, role } = shot
    assert.match(role, /^(solo|controller|observer)$/)
    assert.match(name, /^[a-z0-9-]+$/)
    assert.equal(name, [role, width + 'x' + height, panel].join('-'), 'HUD screen name')
    const file = name + '.png'
    if (source !== out) await copyFile(join(source, file), join(out, file))
    const key = panel + ' · ' + width + ' × ' + height
    if (!rows.has(key)) rows.set(key, [])
    let cell = '<figure><figcaption>' + escape(role) + '</figcaption>' + image(file)
    if (baseline) {
      const expected = join(out, 'expected', file)
      await copyFile(join(baseline, file), expected)
      const { changed, bounds } = await difference(join(out, file), expected, join(out, 'diff', file), shot)
      shot.changedPixels = changed
      shot.changedBounds = bounds
      if (changed) changes.push(name)
      const region = bounds ? ` · ${bounds.width} × ${bounds.height} at (${bounds.x}, ${bounds.y})` : ''
      cell += '<details' + (changed ? ' open' : '') + '><summary>' + changed +
        ' changed pixels' + region + '</summary>Expected' + image('expected/' + file) +
        'Difference' + image('diff/' + file) + '</details>'
    }
    rows.get(key).push(cell + '</figure>')
  }
  const sections = []
  for (const [key, cells] of rows) {
    assert.equal(cells.length, 3, key)
    sections.push('<h2>' + escape(key) + '</h2><section>' + cells.join('') + '</section>')
  }
  await writeFile(join(out, 'captures.json'), JSON.stringify(report, null, 2) + '\n')
  const heading = escape(engine + ' ' + version + ' · ' + deviceScaleFactor + '×')
  const status = baseline ? changes.length + ' of ' + captures.length + ' screens changed' : 'Capture only · awaiting baseline review'
  await writeFile(join(out, 'index.html'), `<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>First Street HUD review</title>
<style>
body{margin:2vw;font:1rem system-ui;background:#122026;color:#f4f9fa}
section{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:1vw}
figure{margin:0}figcaption{text-transform:capitalize}a,summary{color:#80e8b9;cursor:pointer}
img{display:block;width:100%;margin:.5rem 0}h2{margin-top:2rem;text-transform:capitalize}
@media(max-width:780px){section{grid-template-columns:1fr;gap:1rem}}
</style>
<h1>First Street HUD review</h1><p>${heading} · ${status} · <a href="captures.json">Run details</a>
${baseline ? ' · <a href="expected/captures.json">Reference details</a>' : ''}</p>
<p>Compare Doc and the same Level 2 bay before opening. Solo has time controls and a workshop.
The controller and viewer share station readings. Each tab has its own permissions and notification history.</p>
${sections.join('\n')}</html>\n`)
  assert.deepEqual(changes, [], 'Review the changed images in ' + join(out, 'index.html'))
}

