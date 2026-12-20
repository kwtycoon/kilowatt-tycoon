import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { mkdtemp, readFile, rm, symlink } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import sharp from 'sharp'
import { prepareReview, writeReview } from './hud-report.mjs'

function run(height = 1) {
  const captures = ['solo', 'controller', 'observer'].map(role => ({
    name: role + '-2x' + height + '-dock', panel: 'dock', role, width: 2, height,
  }))
  return { engine: 'chromium', version: 'fixture', deviceScaleFactor: 1, captures }
}

async function fixture(t, height = 1) {
  const root = await mkdtemp(join(tmpdir(), 'kwt-review-'))
  t.after(() => rm(root, { recursive: true, force: true }))
  const baseline = join(root, 'reference')
  const output = join(root, 'current')
  for (const folder of [baseline, output]) {
    await prepareReview(folder)
    for (const { name } of run(height).captures) {
      await sharp({ create: { width: 2, height, channels: 3, background: 'black' } })
        .png().toFile(join(folder, name + '.png'))
    }
  }
  await writeReview(baseline, run(height))
  return { baseline, output, root }
}

test('review compares each role and writes differences before rejecting a changed screen', async t => {
  const { baseline, output } = await fixture(t)
  await prepareReview(output, baseline)
  await writeReview(output, run(), baseline)
  const image = 'observer-2x1-dock.png'
  const prior = await readFile(join(baseline, image))
  await sharp(Buffer.from([0, 0, 0, 35, 0, 0]), { raw: { width: 2, height: 1, channels: 3 } })
    .png().toFile(join(output, image))
  await assert.rejects(writeReview(output, run(), baseline), /Review the changed images/)
  const summary = JSON.parse(await readFile(join(output, 'captures.json'), 'utf8'))
  assert.deepEqual(summary.captures.map(s => s.changedPixels), [0, 0, 1])
  assert.deepEqual(summary.captures.map(s => s.changedBounds), [
    null, null, { x: 1, y: 0, width: 1, height: 1 },
  ])
  assert.deepEqual(await readFile(join(output, 'expected', image)), prior)
  assert.deepEqual(await readFile(join(baseline, image)), prior)
  const html = await readFile(join(output, 'index.html'), 'utf8')
  assert.match(html, /1 of 3 screens changed/)
  assert.match(html, /1 × 1 at \(1, 0\)/)
  assert.match(html, /href="expected\/captures.json"/)
  const mask = await sharp(join(output, 'diff', image)).raw().toBuffer()
  assert.deepEqual([...mask], [0, 0, 0, 140, 35, 0])
})

test('report the full extent of separate changes, including both edges', async t => {
  const { baseline, output } = await fixture(t, 2)
  const current = run(2)
  const name = current.captures[0].name + '.png'
  const raw = { width: 2, height: 2, channels: 3 }
  const rgb = Buffer.alloc(12)
  rgb[4] = 1
  rgb[8] = 1
  await sharp(rgb, { raw }).png().toFile(join(output, name))
  await assert.rejects(writeReview(output, current, baseline), /Review the changed images/)
  assert.equal(current.captures[0].changedPixels, 2)
  assert.deepEqual(current.captures[0].changedBounds, { x: 0, y: 0, width: 2, height: 2 })
})

test('reject a reference pointing to the output, another browser or an incomplete run', async t => {
  const { baseline, output, root } = await fixture(t)
  const alias = join(root, 'alias')
  await symlink(baseline, alias, 'dir')
  await assert.rejects(prepareReview(alias, baseline), /previous run/)
  await assert.rejects(writeReview(output, { ...run(), engine: 'firefox' }, baseline), /Reference browser/)
  await assert.rejects(writeReview(output, run(2), baseline), /Reference screens/)
})


test('compare saved runs without launching the game or rewriting either artifact', async t => {
  const { baseline, output, root } = await fixture(t)
  await writeReview(output, run())
  const compare = dest => promisify(execFile)(process.execPath, [
    fileURLToPath(new URL('../tools/compare-hud.mjs', import.meta.url)), baseline, output, dest,
  ])
  const same = join(root, 'same')
  await compare(same)
  assert.match(await readFile(join(same, 'index.html'), 'utf8'), /0 of 3 screens changed/)
  const file = 'controller-2x1-dock.png'
  await sharp(Buffer.from([0, 1, 0, 0, 0, 0]), { raw: { width: 2, height: 1, channels: 3 } })
    .png().toFile(join(output, file))
  const changed = join(root, 'changed')
  await assert.rejects(compare(changed), /Review the changed images/)
  assert.deepEqual(await readFile(join(changed, file)), await readFile(join(output, file)))
  assert.deepEqual(await readFile(join(changed, 'expected', file)), await readFile(join(baseline, file)))
  assert.match(await readFile(join(changed, 'index.html'), 'utf8'), /1 of 3 screens changed/)
  for (const folder of [baseline, output]) {
    await assert.rejects(compare(folder), /EEXIST/)
    const original = JSON.parse(await readFile(join(folder, 'captures.json'), 'utf8'))
    assert.deepEqual(original, run())
  }
})

test('an empty, duplicate or mislabeled series cannot count as a comparison', async t => {
  const { output } = await fixture(t)
  const duplicate = run()
  duplicate.captures[1] = duplicate.captures[0]
  await assert.rejects(writeReview(output, duplicate), /duplicate/i)
  const wrongRole = run()
  wrongRole.captures[1].role = 'solo'
  await assert.rejects(writeReview(output, wrongRole), /name/i)
  await assert.rejects(writeReview(output, { ...run(), captures: [] }), /empty/i)
})
