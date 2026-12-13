// Run node v2/tools/panel.mjs to print the shared garage panel and barricade atlas.
// UVs live with the hard-surface batches in live/garage/panel.
import { resolve } from 'node:path'
import sharp from 'sharp'

const art = resolve(import.meta.dirname, '../art')
const fontfile = resolve(art, 'Lato-Bold.ttf')
const pages = []
let currentPlate
const white = '#f6f3de', ink = '#102430', orange = '#ffc445', red = '#be251e'
function plate(left, top, width, height, fill, detail = '') {
  currentPlate = {left, top, width, height}
  if (left < 0 || top < 0 || left + width > 2048 || top + height > 3072) throw Error('Panel plate outside atlas')
  const input = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">
    <rect width="100%" height="100%" fill="${fill}"/>${detail}</svg>`)
  pages.push({ left, top, input })
}
async function text(word, color, left, top, w, h, fit = 'contain') {
  const p = currentPlate
  if (left < p.left || top < p.top || left+w > p.left+p.width || top+h > p.top+p.height) {
    throw Error(`Panel legend "${word}" outside its plate at ${p.left},${p.top}`)
  }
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
await text('DP–01   •   2K2588–M',ink,1808,89,224,23,'fill')
plate(1792,128,256,128,orange)
await text('ALL BAYS',ink,1803,162,234,61,'fill')

plate(0,256,960,128,white)
for (let n=0;n<10;n++) await text(String(n),ink,96*n+9,270,78,100)
plate(960,256,256,128,ink)
await text('BAY',white,981,279,214,82,'fill')
plate(1216,256,384,128,ink)
await text('ROW',orange,1244,277,328,86,'fill')
plate(1600,256,448,128,ink)
await text('EV   kW','#c9e8dc',1628,278,390,84)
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
await text('BAYS',white,1548,414,232,68,'fill')
plate(1792,384,256,128,ink)
await text('LOAD',white,1810,415,220,66,'fill')
plate(1536,512,256,256,'#f3efd9',`
  <path d="M18 132A110 110 0 0 1 238 132" stroke="#2f8376" stroke-width="12" fill="none"/>
  <path d="M217 67A110 110 0 0 1 238 132" stroke="${red}" stroke-width="12" fill="none"/>
  <path d="M25 207H231" stroke="#828675" stroke-width="2"/>
  ${Array.from({length:21},(_,i)=>`<path d="M128 24v${i%5===0?23:12}" stroke="${ink}"
    stroke-width="${i%5===0?5:3}" transform="rotate(${(i-10)*9},128,132)"/>`).join('')}
  <circle cx="128" cy="132" r="20" fill="#d8d5c2" stroke="#808375" stroke-width="3"/>`)
await text('0',ink,1550,658,22,25)
await text('50',ink,1645,566,38,23)
await text('100',ink,1726,658,56,25)
await text('%',ink,1637,674,54,36)
await text('GRID LOAD',ink,1592,729,144,20,'fill')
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

// The lower sheet is for the fitted metalwork. All site plates have the
// same physical height. Matching accent strips sit on the cabinet fascia.
const sites = [
  ['FIRST STREET', 'FS', '#c2432f'],
  ['QUICKCHARGE', 'QC', '#197755'],
  ['CENTRAL FLEET', 'CF', '#e29a25'],
  ['SCOOTER ALLEY', 'SA', '#278e97'],
  ['BREAKWATER', 'BM', '#176891'],
  ['DIRTWORKS', 'DW', '#ca6714'],
]
for (const [i,[name,letters,colour]] of sites.entries()) {
  const top=1024+i*160
  plate(0,top,1024,160,ink,`
    <path d="M9 9h140v142H9z" fill="${colour}"/>
    <path stroke="#7f989f" stroke-width="3" d="M180 109h809"/>
    <circle cx="988" cy="27" r="6" fill="#6f868e"/>
    <circle cx="988" cy="131" r="6" fill="#6f868e"/>`)
  await text(letters,i===2?ink:white,25,top+44,106,72)
  await text(name,white,179,top+22,775,70,'fill')
  await text('STATION SERVICES    /    POWER DISTRIBUTION','#afd1d2',181,120+top,732,22,'fill')
}

// A curbside nameplate fits in the remaining strip under the quarry.
plate(0,1984,1024,64,ink,'<path d="M8 4h140v56H8z" fill="#16745f"/>')
await text('CS',white,25,1997,106,38,'fill')
await text('CANAL STREET',white,179,1995,775,42,'fill')

// The trail sign uses the shorter strip directly below the number set.
plate(1024,2176,1024,96,ink,`
  <path d="M8 6h140v84H8z" fill="#137fac"/>
  <path d="M180 65h810" stroke="#9ccadd" stroke-width="2"/>`)
await text('FP',white,1048,2201,106,44,'fill')
await text('FROSTPEAK',white,1203,2188,775,42,'fill')
await text('RESORT SERVICES    /    POWER DISTRIBUTION','#afd1d2',1205,2248,732,13,'fill')

// Plated rating decal, a circuit trace on the inner leaf and a louvred
// wire duct. These stay sharp when the service lens is brought up close.
plate(1024,1024,512,640,'#ced3c9',`
  <rect width="512" height="92" fill="${ink}"/>
  <path d="M40 121h432v271H40z" fill="#f0efdf" stroke="#5f767a" stroke-width="4"/>
  <g fill="none" stroke="${ink}" stroke-width="5">
    <path d="M24 481h464m-464 49h464m-464 49h464"/>
  </g>
  <path d="M24 615h256" stroke="#217f84" stroke-width="8"/>`)
await text('SERVICE LOG',white,1069,1043,422,50,'fill')
await text('DATE',ink,1050,1443,76,24,'fill')
await text('WORK ORDER',ink,1190,1443,172,24,'fill')
await text('SIGN',ink,1420,1443,70,24,'fill')
plate(1536,1024,512,256,'#d9dcd3',`
  <path d="M10 10h492v236H10z" fill="none" stroke="${ink}" stroke-width="5"/>
  <path d="M16 92h480M16 135h480M16 181h480" stroke="${ink}" stroke-width="3"/>
  ${Array.from({length:82},(_,j)=>`<path d="M${301+j*2.2} 192v42" stroke="${ink}" stroke-width="${1+j%5*.27}"/>`).join('')}`)
await text('kW   /   STATION SYSTEMS',ink,1568,1050,443,43,'fill')
await text('TYPE    DP–01    •    OUTDOOR',ink,1565,1125,430,25,'fill')
await text('SERIES   0326        19–84–C',ink,1565,1172,432,22,'fill')
await text('LOT    28F9',ink,1565,1222,207,28,'fill')
plate(1536,1280,512,128,ink,'<path stroke="#81939a" stroke-width="3" d="M12 12h488v104H12z" fill="none"/>')
await text('MAIN',white,1651,1306,282,75,'fill')
plate(1536,1408,512,128,'#43525a','<path stroke="#9ea9a8" stroke-width="4" d="M30 64h83m286 0h83"/>')
await text('SPARE','#d4d4c9',1666,1445,252,57,'fill')
plate(1536,1536,512,128,ink,`<path stroke="#718489" stroke-width="4" d="M6 5h500v118H6z"/>
  ${Array.from({length:24},(_,j)=>`<path stroke="#acb5af" stroke-width="${j%5+2}" d="M${363+5*j} 24v82"/>`).join('')}`)
await text('KWT   •   DP–01',white,1563,1559,291,44,'fill')
await text('STATION   SERIES','#afb7b3',1565,1616,288,22,'fill')
plate(1024,1664,1024,128,'#10191e',Array.from({length:32},(_,i)=>
  `<rect x="${32*i+5}" y="1" width="21" height="126" rx="4" fill="#636f73"/><path stroke="#9ba09d" stroke-width="4" d="M${32*i+7} 7v114"/>`).join(''))
plate(0,2048,1024,224,ink,`<path fill="${orange}" d="M20 15h190v194H20z"/>
  <g transform="translate(37 26) scale(1.65)">${bolt}</g>
  <path stroke="#73919a" stroke-width="5" d="M244 147h739"/>`)
await text('SWITCHBOARD',white,250,2082,730,85,'fill')
await text('BAY   DISTRIBUTION',white,251,2217,492,35,'fill')
plate(1024,1792,1024,256,'#36424d',`
  <path d="M32 36h960M32 212h960" stroke="#879697" stroke-width="5"/>
  ${Array.from({length:58},(_,i)=>`<path d="M${39+i*16.5} 64v119" stroke="#202830" stroke-width="9"/>`).join('')}`)

// Breaker and feeder legends. Compose current ratings from digits in the
// game so a new contract or partial feeder needs no extra hand-drawn label.
plate(1024,2048,1024,128,ink)
for (const [i,glyph] of [...'0123456789A'].entries()) {
  await text(glyph,i===10?orange:white,1024+i*88+7,2060,74,104,'fill')
}
for (const [i,name] of ['240 V   2P','220 V   1P+N','480 V   3P','380 V   3P'].entries()) {
  const x=i*512
  plate(x,2272,512,112,'#dbe7e4')
  await text(name,ink,x+21,2291,470,74,'fill')
}
// Trip and protection release inserts. Contents are indexed by equipment,
// not by station or plug colour.
for (const [i,name] of ['PIER  GF','SHORE  GF','MARINA  GF','GROUND FAULT'].entries()) {
  const x=i*384
  plate(x,2384,384,96,'#1b7569')
  await text(name,white,x+14,2404,356,56,'fill')
}
plate(1536,2384,512,96,orange)
await text('SERVICE PAD   /   DP–01',ink,1553,2405,478,54,'fill')
for (const [i,name] of ['AC','DC 50','DC 100','DC 150','DC 350','MCS','FEED','MAIN'].entries()) {
  const x=i*256
  plate(x,2480,256,96,['#1a716e','#335569','#335569','#335569','#284661','#853b21','#88551a','#222f37'][i])
  await text(name,white,x+14,2500,228,56)
}
plate(0,2576,768,96,ink)
await text('DISCONNECT   /   SERVICE PAD',white,14,2593,740,62,'fill')
plate(768,2576,256,96,orange)
await text('DP–01',ink,786,2594,220,60,'fill')
plate(1024,2576,512,160,'#0d2027',`
  <rect x="8" y="8" width="496" height="144" rx="6" fill="none" stroke="#728188" stroke-width="4"/>
  <rect x="24" y="24" width="236" height="78" rx="5" fill="#96beb4"/>
  <path d="M34 60h58l10 -19l13 45l18 -42l20 16h94" stroke="#20534e" stroke-width="5" fill="none"/>
  <g fill="#b01816"><circle cx="310" cy="61" r="21"/></g>
  <g fill="#c9d4ce"><circle cx="379" cy="61" r="21"/><circle cx="451" cy="61" r="21"/></g>`)
await text('TRIP   UNIT','#b8d2ca',1052,2691,227,28,'fill')
await text('L     S     I','#b8d2ca',1324,2691,174,28,'fill')
plate(1536,2576,512,160,ink,`<path stroke="#73919a" stroke-width="4" d="M17 95h478"/>`)
await text('MCS',white,1571,2592,168,62,'fill')
await text('1 MW',orange,1821,2594,184,61,'fill')
await text('POWER   CELL','#bfd2d5',1572,2684,426,34,'fill')
for (const [i,name] of ['PANELBOARD','SWITCHGEAR'].entries()) {
  const x=i*1024
  plate(x,2736,1024,224,ink,`<path fill="${orange}" d="M20 15h190v194H20z"/>
    <g transform="translate(37 26) scale(1.65)">${bolt}</g>
    <path stroke="#73919a" stroke-width="5" d="M244 147h739"/>`)
  await text(name,white,x+250,2770,730,85,'fill')
  await text('BAY   DISTRIBUTION',white,x+251,2905,492,35,'fill')
}
plate(0,2960,512,112,ink)
await text('BUS',white,34,2978,444,76,'fill')

// Terminal inserts, reference source and the independent meter display.
for (const [i,mark] of ['L1','L2','L3','N','L','PE','DC−','DC+'].entries()) {
  const x=512+i*108
  plate(x,2960,108,64,'#162632')
  await text(mark,white,x+4,2966,100,52)
}
plate(1376,2960,384,64,ink)
await text('PROVER   240 V',white,1386,2968,364,48,'fill')
for (const [i,mark] of ['V AC','V DC'].entries()) {
  const x=1760+i*144
  plate(x,2960,144,64,'#c2e8d9')
  await text(mark,ink,x+4,2969,136,46)
}
// LCD uses the same screen tint around all digits, including in transit.
const digits = {'0':'abcdef','2':'abdeg','4':'bcfg','8':'abcdefg','-':'g'}
const segments = ['M5 5h22','M30 8v13','M30 27v13','M5 43h22','M2 27v13','M2 8v13','M5 24h22']
for (const [i,mark] of ['0.0','220','240','480','---'].entries()) {
  const x=512+i*152
  const strokes = [...mark].map((digit,offset) => {
    if (digit==='.') return '<circle cx="91" cy="42" r="3.5" fill="#102430"/>'
    const dx=14+offset*46+(mark==='0.0' && offset===0?32:0)
    return [...digits[digit]].map(s =>
      `<path transform="translate(${dx} 0)" stroke="${ink}" stroke-width="${'adg'.includes(s)?5.4:7.4}" d="${segments[s.charCodeAt(0)-97]}"/>`).join('')
  }).join('')
  plate(x,3024,152,48,'#c2e8d9',strokes)
}
plate(1272,3024,384,48,ink)
await text('TRUE RMS',white,1288,3032,352,32,'fill')
plate(1656,3024,392,48,ink)
await text('COM               V',white,1666,3029,372,38,'fill')

// Light ink wear. Fixed seed keeps the generated image reproducible.
let seed = 0x5e8
const rand = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296)
const scratches = Array.from({length:3400},()=>{
  const len = rand()**4*15+1
  const opacity = 0.08+rand()*0.16
  return `<path stroke="${rand()<.5?'#eee4c8':'#4f4845'}" stroke-width="${1+rand()}" opacity="${opacity}"
    d="M${rand()*2048} ${rand()*3072}l${len} ${len*(rand()-.5)}"/>`
}).join('')
plate(0,0,2048,3072,'none',scratches)
await sharp({create:{width:2048,height:3072,channels:3,background:ink}})
  .composite(pages).removeAlpha().png().toFile(resolve(art,'charger/panel.png'))

// Powder-coat relief, scattered scuffs and variable gloss. The continuous
// tile spans the case as one surface and is stretched along brushed parts.
const size = 512
const tile = size * size
const pigment = Buffer.alloc(tile * 3), normal = Buffer.alloc(tile * 3), material = Buffer.alloc(tile * 3)
const height = new Float32Array(tile)
const field = period => {
  const grid = Float32Array.from({length: period ** 2}, () => rand() * 2 - 1)
  const sample = (i,j) => grid[(j%period)*period + i%period]
  const smooth = t => t*t*(3-2*t)
  const mix = (a,b,t) => a+(b-a)*t
  return (x,y) => {
    const u = x*period/size, v = y*period/size, i = Math.floor(u), j = Math.floor(v)
    const a = smooth(u-i), b = smooth(v-j)
    return mix(mix(sample(i,j),sample(i+1,j),a),mix(sample(i,j+1),sample(i+1,j+1),a),b)
  }
}
const dust = field(12), speckle = field(61), enamel = field(195)
const at = (x,y) => ((x+size)%size) + ((y+size)%size)*size
const byte = x => Math.round(Math.min(255,Math.max(0,x)))
for (let i=0;i<tile;i++) {
  const x=i%size, y=Math.floor(i/size)
  const wide=dust(x,y), mid=speckle(x,y), edge=enamel(x,y)
  const fleck=rand()**120, grain=rand()-.5
  const value=byte(244+4*wide+4*mid+5*edge+grain*10-fleck*42)
  pigment.fill(value,3*i,3*i+3)
  height[i]=wide*.35+mid*.24+edge*.10+grain*.068-fleck*.20
  material.set([255,byte(177+wide*18+mid*10+grain*29+edge*12+fleck*39),255],3*i)
}
for (let j=0;j<64;j++) {
  const x0=rand()*size, y0=rand()*size, t=rand()*Math.PI, d=4+rand()**3*61
  const depth=rand()
  for (let k=0;k<d;k++) {
    const i=at(Math.round(x0+Math.cos(t)*k),Math.round(y0+Math.sin(t)*k))
    const mask=Math.sin(Math.PI*k/d)*depth*(.65+rand()*.35)
    height[i]-=0.31*mask
    pigment.fill(byte(241-66*mask),3*i,3*i+3)
    material[3*i+1]=byte(178-mask*119)
  }
}
for (let y=0;y<size;y++) for (let x=0;x<size;x++) {
  const dx=(height[at(x-1,y)]-height[at(x+1,y)])*.31
  const dy=(height[at(x,y+1)]-height[at(x,y-1)])*.31
  const k=127/Math.hypot(dx,dy,1)
  normal.set([byte(128+k*dx),byte(128+k*dy),byte(128+k)],3*at(x,y))
}
for (const [name,bytes] of [['grain',pigment],['normal',normal],['rm',material]]) {
  await sharp(bytes,{raw:{width:size,height:size,channels:3}})
    .jpeg({quality:92,chromaSubsampling:'4:4:4'})
    .toFile(resolve(art,'charger/panel-'+name+'.jpg'))
}
