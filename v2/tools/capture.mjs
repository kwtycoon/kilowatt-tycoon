import { mkdir, writeFile } from 'node:fs/promises';
import { parseArgs } from 'node:util';
import { chromium } from 'playwright';
import sharp from 'sharp';
import { startPreview } from './preview.mjs';

const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: {
    width: { type: 'string', default: '1672' },
    height: { type: 'string', default: '941' },
    at: { type: 'string' },
    compare: { type: 'string' },
    strict: { type: 'boolean' },
  },
});
const [name = 'station'] = positionals;
const { compare, strict, at } = values;
const width = Number(values.width);
const height = Number(values.height);
const validName = /^[\w-]+$/;
if (positionals.length > 1 || !validName.test(name)
  || (compare !== undefined && (!validName.test(compare) || compare === name))
  || (strict && !compare)
  || (at !== undefined && (!/^\d+$/.test(at) || Number(at) > 720))
  || ![width, height].every(n => Number.isInteger(n) && n > 0 && n <= 4096)) {
  throw new Error('Usage: npm run capture -- [name] [--at 0..720] [--compare other-name [--strict]] [--width 1672 --height 941]');
}

async function capture() {
  const { url, close } = await startPreview();
  let browser;
  try {
    browser = await chromium.launch();
    const page = await browser.newPage({
      viewport: { width, height }, deviceScaleFactor: 1, locale: 'en-US', timezoneId: 'UTC',
    });
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('response', response => {
      if (!response.ok() && response.status() >= 400) errors.push(`${response.status()} ${response.url()}`);
    });
    const query = new URLSearchParams({ capture: '1' });
    if (at !== undefined) query.set('at', String(Number(at)));
    await page.goto(`${url}?${query}`);
    try {
      await page.waitForSelector('html[data-ready="true"]', { state: 'attached', timeout: 15_000 });
      await page.evaluate(() => document.fonts.ready);
      return await page.screenshot({ animations: 'disabled' });
    } finally {
      if (errors.length) throw new Error(errors.join('\n'));
    }
  } finally {
    await browser?.close();
    await close();
  }
}

async function compareFrame(frame, before) {
  const baseline = `captures/${before}.png`;
  const { data, info } = await sharp(baseline).removeAlpha().raw().toBuffer({ resolveWithObject: true });
  if (info.width !== width || info.height !== height) {
    throw new Error(`Baseline is ${info.width}x${info.height}. Match its --width and --height.`);
  }
  const pixels = await sharp(frame).removeAlpha().raw().toBuffer();
  let changed = 0;
  for (let i = 0; i < pixels.length; i += 3) {
    const different = pixels[i] !== data[i] || pixels[i+1] !== data[i+1] || pixels[i+2] !== data[i+2];
    if (different) changed++;
    pixels.fill(different ? 255 : 0, i, i + 3);
  }
  const prefix = `captures/${before}-vs-${name}`;
  await sharp(pixels, { raw: { width, height, channels: 3 } }).png().toFile(`${prefix}.diff.png`);
  await sharp({ create: { width: width * 2, height, channels: 3, background: 'black' } })
    .composite([{ input: baseline, left: 0, top: 0 }, { input: frame, left: width, top: 0 }])
    .png().toFile(`${prefix}.png`);
  console.log(`${prefix}.png • ${changed} changed pixels (${(changed * 100 / width / height).toFixed(3)}%)`);
  if (strict && changed > 0) process.exitCode = 1;
}

await mkdir('captures', { recursive: true });
const frame = await capture();
const output = `captures/${name}.png`;
await writeFile(output, frame);
console.log(output);
if (compare) await compareFrame(frame, compare);
