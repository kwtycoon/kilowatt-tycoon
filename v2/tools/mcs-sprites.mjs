// Classic view of the same single-lead dispenser as bevy/charger/mcs.rs.
// Rebuild all four charge states with node v2/tools/mcs-sprites.mjs.
import sharp from 'sharp'
import { mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'

const dir = resolve(import.meta.dirname, '../../assets/chargers/mcs')
await mkdir(dir, { recursive: true })
const rect = (x,y,w,h,c,r=4) =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${c}"/>`
const stroke = (path, color, width) =>
  `<path d="${path}" stroke="${color}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" fill="none"/>`
const repeat = (n,f) => Array.from({length:n}, (_,i) => f(i)).join('')
const black = '#192434', steel = '#536579', amber = '#f8bc49', enamel = '#f6f2e7'
const cable = 'M307 296 C330 368 265 502 349 502 C414 502 390 325 379 255'

for (const [state, light, glyph] of [
  ['available', '#4be7a8', 'M163 205l14 15 29-36'],
  ['charging', '#57cdff', 'M190 178l-23 28h28l-20 25'],
  ['warning', '#ffb92f', 'M182 181v25m0 16v1'],
  ['offline', '#ff625a', 'M165 187l35 35m-35 0 35-35'],
]) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="416" height="560">
    <defs>
      <linearGradient id="case" x2="0.1" y2="1">
        <stop stop-color="#fffdf6"/><stop offset="1" stop-color="#cbc8bf"/>
      </linearGradient>
      <linearGradient id="cap" x2="0" y2="1">
        <stop stop-color="#e34a46"/><stop offset="1" stop-color="#a42837"/>
      </linearGradient>
    </defs>
    ${rect(15,503,286,44,black,10)+rect(7,535,302,17,'#8994a2',6)}
    ${rect(9,51,298,465,'url(#case)',17)+rect(111,60,5,445,'#afb1b0')}
    ${rect(5,20,306,55,'url(#cap)',11)+rect(5,37,306,9,light,1)+rect(5,57,306,5,enamel,1)}
    ${rect(21,90,78,408,black,8)+rect(29,140,62,4,amber)}
    ${stroke('M32 125v-20l7 12 6-12v20m22-20H53v20h14m21-20H74v10h14v10H74',enamel,4)}
    ${repeat(33,i => rect(29,155+i*10,62,5,steel,2))}
    ${rect(128,101,161,176,'#334154',15)+rect(135,111,147,154,black,10)}
    ${rect(147,127,123,13,light,6)+rect(147,159,72,89,'#304b5a',6)+stroke(glyph,light,9)}
    ${rect(228,169,41,43,steel,6)+rect(232,229,34,13,amber,5)}
    ${rect(138,301,44,44,amber,22)+rect(144,307,32,32,'#b52c3b',16)}
    ${repeat(10,i => repeat(6,j => rect(206+j*13,352+i*13,8,8,steel)))}
    ${rect(130,452,54,20,'#b7b4aa')+rect(137,457,40,8,amber)}
    ${rect(302,254,29,52,steel,12)+stroke(cable,black,19)+stroke(cable,amber,3)}
    ${rect(295,145,29,53,steel,7)+stroke('M321 171C342 171 374 158 379 255',black,24)}
    ${stroke('M332 176Q324 247 377 247',black,10)+stroke('M369 253l20-2',amber,8)}
  </svg>`
  await sharp(Buffer.from(svg)).png().toFile(resolve(dir, 'charger_mcs_'+state+'.png'))
}
