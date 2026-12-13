import { copyFile, mkdir } from 'node:fs/promises';
import sharp from 'sharp';

// Sprite rectangles are authored in source pixels. Preserve sheet geometry and alpha.
const sheets = {
  site: [1672, 941],
  night: [1672, 941],
  cars: [1536, 1024],
  chargers: [1536, 1024],
  crew: [1774, 887],
};

await mkdir('public/art', { recursive: true });
await copyFile('../assets/ui/apple-touch-icon.png', 'public/mark.png');
await Promise.all(Object.entries(sheets).map(async ([name, [width, height]]) => {
  const path = `art/${name}.png`;
  const image = sharp(path);
  const info = await image.metadata();
  if (info.width !== width || info.height !== height) {
    throw new Error(`${path} is ${info.width}x${info.height}. Expected ${width}x${height} for the current layout.`);
  }
  const background = name === 'site' || name === 'night';
  if (background && info.hasAlpha) throw new Error(`${path} must be opaque RGB`);
  if (!background && !info.hasAlpha) throw new Error(`${path} requires an alpha channel`);
  await image.webp({ quality: 93, alphaQuality: 100, smartSubsample: true })
    .toFile(`public/art/${name}.webp`);
}));
