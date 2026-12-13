import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import sharp from 'sharp';

const layout = JSON.parse(await readFile('src/layout.json', 'utf8'));

for (const name of ['site', 'night', 'cars', 'chargers', 'crew']) {
  test(`${name} preserves dimensions and transparency in the built game`, async () => {
    const source = sharp(`art/${name}.png`);
    const packed = sharp(`dist/art/${name}.webp`);
    const original = await source.metadata();
    const result = await packed.metadata();
    assert.equal(result.format, 'webp');
    assert.equal(result.width, original.width);
    assert.equal(result.height, original.height);
    const background = name === 'site' || name === 'night';
    assert.equal(result.hasAlpha, !background);
    if (background) {
      assert.equal(layout.width, original.width);
      assert.equal(layout.height, original.height);
      return;
    }
    const expected = await source.extractChannel('alpha').raw().toBuffer();
    const actual = await packed.extractChannel('alpha').raw().toBuffer();
    assert.ok(expected.includes(0) && expected.some(alpha => alpha > 240), 'sheet should contain cutouts');
    assert.ok(expected.equals(actual), 'alpha channel changed');

    for (const sprite of layout[name]) {
      const [x, y, width, height] = name === 'chargers' ? sprite.rect : sprite;
      assert.ok(x >= 0 && y >= 0 && width > 0 && height > 0, `invalid ${name} rectangle`);
      assert.ok(x + width <= original.width && y + height <= original.height,
        `${name} sprite at ${x},${y} exceeds sheet bounds`);
    }
  });
}

test('the HUD badge matches the existing brand asset', async () => {
  const source = await readFile('../assets/ui/apple-touch-icon.png');
  assert.ok(source.equals(await readFile('dist/mark.png')));
});
