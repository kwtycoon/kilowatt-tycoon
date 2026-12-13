import sharp from 'sharp'
import { resolve } from 'node:path'
const fontfile = resolve('art/Lato-Bold.ttf')
await sharp({ text: { text: '<i>QUICK CHARGE</i>', font: 'Lato Bold 100', fontfile, rgba:true, dpi: 145 } })
  .ensureAlpha().linear([0,0,0,1],[255,255,255,0]).png().toFile('art/sign.png')
await sharp(Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256"><defs><radialGradient id="a"><stop stop-opacity=".96"/><stop offset=".52" stop-opacity=".72"/><stop offset="1" stop-opacity="0"/></radialGradient></defs><circle cx="128" cy="128" r="128" fill="url(#a)"/></svg>`)).png().toFile('art/contact.png')
for (let n = 1; n <= 8; ++n) {
  await sharp({ text: { text: '0' + n, font: 'Lato Bold 84', fontfile, rgba:true, dpi: 96 } })
    .ensureAlpha().linear([0,0,0,1],[255,255,255,0]).png().toFile('art/bay' + n + '.png')
}
