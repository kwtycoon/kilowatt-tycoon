// Run node v2/tools/panel.mjs to print the shared garage panel and barricade atlas.
// UVs live with the hard-surface batches in live/garage/panel.
import { resolve } from 'node:path'
import sharp from 'sharp'

const art = resolve(import.meta.dirname, '../art')
const fontfile = resolve(art, 'Lato-Bold.ttf')
const pages = []
const white = '#f6f3de', ink = '#102430', orange = '#ffc445', red = '#be251e'
function plate(left, top, width, height, fill, detail = '') {
  const input = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">
    <rect width="100%" height="100%" fill="${fill}"/>${detail}</svg>`)
  pages.push({ left, top, input })
}
async function text(word, color, left, top, w, h, fit = 'contain') {
  const input = await sharp({text: {
    text: `<span foreground="${color}">${word}</span>`,
    rgba: true, fontfile, font: 'Lato Bold 120',
  }}).resize(w,h,{fit, background: '#0000'}).png().toBuffer()
  pages.push({left, top, input})
}
const bolt = `<path d="M51 4h29L58 42h23L32 100l12-42H22z" fill="${ink}"/>`
const hazard = `<path d="M56 5L110 100H2z" stroke-linejoin="round" stroke="${ink}" stroke-width="7" fill="${orange}"/>
  <g transform="translate(23 26) scale(.61)">${bolt}</g>`
const bar = (w,h,colour) => Array.from({length:Math.ceil((w+2*h)/64)},(_,i)=>
  `<path d="M${i*64-h} 0h32l${h} ${h}h-32z" fill="${colour}"/>`).join('')

plate(0,0,768,256,ink,`
  <rect x="8" y="8" width="752" height="240" fill="none" stroke="#85a3ab" stroke-width="4"/>
  <path fill="${orange}" d="M26 26h202v204H26z"/>
  <g transform="translate(42 42) scale(1.7)">${bolt}</g>
  <path stroke="#8e9d96" stroke-width="4" d="M262 160h466"/>`)
await text('POWER',white,262,40,466,101,'fill')
await text('DISTRIBUTION PANEL',white,265,177,460,37,'fill')

plate(768,0,384,256,white,`
  <rect x="5" y="5" width="374" height="246" fill="none" stroke="${ink}" stroke-width="8"/>
  <rect x="12" y="12" width="360" height="81" fill="${red}"/>
  <g transform="translate(25 108) scale(1.15)">${hazard}</g>`)
await text('DANGER',white,814,26,292,52,'fill')
await text('HIGH',ink,943,119,176,43,'fill')
await text('VOLTAGE',ink,935,173,190,47,'fill')

plate(1152,0,640,192,ink,`<rect x="8" y="8" width="624" height="176" rx="6" fill="none" stroke="${white}" stroke-width="4"/>`)
await text('WORK ZONE',white,1190,45,564,101,'fill')
plate(1792,0,256,128,white,Array.from({length:72},(_,j)=>
  `<path d="M${10+j*3.3} 11v68" stroke="${ink}" stroke-width="${1+(j*j%7)*.36}"/>`).join(''))
await text('DP–800   •   2K2588–M',ink,1808,89,224,23,'fill')
plate(1792,128,256,128,'#919da0')
await text('SPARE',ink,1804,165,232,54,'fill')

plate(0,256,960,128,white)
for (let n=0;n<10;n++) await text(String(n),ink,96*n+9,270,78,100)
plate(960,256,256,128,ink)
await text('BAY',white,981,279,214,82,'fill')
plate(1216,256,384,128,ink)
await text('SHARED',white,1239,284,338,72,'fill')
plate(0,384,1024,128,ink,`<rect x="12" y="12" width="104" height="104" rx="5" fill="${orange}"/>
  <g transform="translate(17 17) scale(.91)">${bolt}</g><path fill="${orange}" d="M934 18h20v92h-20zm30 0h20v92h-20zm30 0h10v92h-10z"/>`)
await text('DISTRIBUTION',white,155,409,744,78,'fill')

// The installed branch count determines the printed diagram and number labels.
plate(1024,384,512,640,white,`
  <rect width="512" height="91" fill="${ink}"/>
  <rect x="15" y="108" width="482" height="369" fill="#d7e1d7"/>
  <g fill="none" stroke="${ink}" stroke-width="9" stroke-linejoin="round">
    <rect x="195" y="125" width="122" height="93" rx="8"/>
    <path d="M256 218v48"/>
  </g>
  <g transform="translate(211 125) scale(.9)">${bolt}</g>
  <path d="M23 535h466m-466 35h466m-466 35h466" stroke="#8b999c" stroke-width="4"/>`)
await text('DIRECTORY',white,1082,403,394,53,'fill')
await text('WORK RECORD',ink,1048,879,221,24,'fill')
await text('SITE SERVICES',ink,1348,1001,165,14,'fill')

plate(1536,384,256,128,ink)
await text('CHECK',white,1548,414,232,68,'fill')
plate(1792,384,256,128,ink)
await text('FEED',white,1810,415,220,66,'fill')
plate(1536,512,256,256,white,`
  <path d="M27 127A102 102 0 0 1 228 127" stroke="#1d7363" stroke-width="12" fill="none"/>
  <path d="M199 69Q225 92 228 127" stroke="${red}" stroke-width="12" fill="none"/>
  ${Array.from({length:25},(_,i)=>`<path d="M128 29v${i%4===0?24:13}" stroke="${ink}"
    stroke-width="${i%4===0?5:3}" transform="rotate(${(i-12)*7.5},128,131)"/>`).join('')}
`)
await text('DP',ink,1622,681,84,44)
for (const [i,label] of ['ON','OFF'].entries()) {
  plate(1792+128*i,512,128,128,ink)
  await text(label,white,1800+128*i,549,112,54,'fill')
}
plate(1792,640,256,128,white,`<g transform="translate(10 12)">${hazard}</g>`)
await text('LOCK',ink,1922,675,114,55)
plate(1536,768,512,256,'#fff7e1',bar(512,256,'#fc501b'))

// Four separate handwritten marks to match the job owner.
const signatures = [
  'M16 70L49 9 42 61M16 52L69 35M55 60Q91 13 74 51T103 41Q132 13 111 54T140 41L161 5Q94 88 168 48M114 25L181 13',
  'M10 58Q58-42 32 48L67 11 55 65Q79 16 87 30T75 53L92 33Q87 88 122 7Q94 49 113 56T143 7Q106 82 158 38Q140 79 183 36Q141 85 200 7L180 61 214 40',
  'M18 32Q107-32 88 21T16 70L38 11M121 33C98 45 84 74 124 58Q149 29 127 31T167 40Q131 78 197 48',
  'M14 26L94 7M57 16Q5 101 80 48Q94 23 69 42T122 37T142 65L177 7Q150 72 178 39T195 52L208 43',
]
for (const [i,name] of ['ANT','MALLARD','DOC','TECH'].entries()) {
  const x=256*i
  plate(x,512,256,400,white,`
    <rect x="8" y="8" width="240" height="384" fill="none" stroke="${ink}" stroke-width="6"/>
    <path fill="${red}" d="M15 53h226v71H15z"/>
    <path stroke="#657271" stroke-width="3" d="M31 329h194"/>
    <path d="${signatures[i]}" transform="translate(20 253) rotate(-3)" fill="none"
     stroke="#1952a5" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>`)
  await text('DANGER',white,x+29,579,198,42,'fill')
  await text('DO NOT',ink,x+28,655,200,40,'fill')
  await text('OPERATE',ink,x+23,704,210,45,'fill')
  await text(name,ink,x+20,857,216,32)
}
plate(0,912,1024,112,orange,bar(1024,112,ink))

// Light ink wear. Fixed seed keeps the generated image reproducible.
let seed = 0x5e8
const rand = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296)
const scratches = Array.from({length:1700},()=>{
  const len = rand()**4*15+1
  const opacity = 0.08+rand()*0.16
  return `<path stroke="${rand()<.5?'#eee4c8':'#4f4845'}" stroke-width="${1+rand()}" opacity="${opacity}"
    d="M${rand()*2048} ${rand()*1024}l${len} ${len*(rand()-.5)}"/>`
}).join('')
plate(0,0,2048,1024,'none',scratches)
await sharp({create:{width:2048,height:1024,channels:3,background:ink}})
  .composite(pages).removeAlpha().png().toFile(resolve(art,'charger/panel.png'))
