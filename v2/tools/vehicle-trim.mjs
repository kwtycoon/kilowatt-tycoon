// Rebuild with node v2/tools/vehicle-trim.mjs. Original fleet markings,
// printed from the bundled Lato Bold font (SIL OFL, see art/OFL.txt).
// Rectangles in v2/live/traffic/special/{cab,heavy,light}.rs use these pixels.
import sharp from 'sharp'
import {resolve} from 'node:path'
const art = resolve(import.meta.dirname,'../art')
const layers = []
const navy = '#133d5d', amber = '#ffb330', white = '#f9f5e8'
function svg(left,top,w,h,paths) {
  layers.push({left,top,input:Buffer.from(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}">${paths}</svg>`)})
}
async function text(label,color,left,top,w,h) {
  const input = await sharp({text: {
    text:`<span foreground="${color}">${label}</span>`, rgba:true,
    fontfile:resolve(art,'Lato-Bold.ttf'),font:'Lato Bold 175'
  }}).resize(w,h,{fit:'fill'}).png().toBuffer()
  layers.push({left,top,input})
}

// Trailer side, original split-chevron route emblem.
svg(0,0,1024,256,`
  <path fill="${navy}" d="M8 187 130 31h93l-67 88h-47l67-80h-39L40 187z"/>
  <path fill="#f29425" d="M56 187h94l88-109h-62l-32 40h31l-31 39H80z"/>
  <path fill="${navy}" d="M188 161H485l-24 20H172zM794 161h179l-14 20H779z"/>
  <path fill="#f29425" d="M984 161h21l-17 20h-19z"/>`)
await text('<i>OVERLAND</i>',navy,221,23,785,117)
await text('F R E I G H T',navy,492,152,268,40)

// Fire engine door shield and apparatus number.
svg(0,256,256,256,`
  <path d="M35 43 121 7l89 36v77q0 68-89 113-86-42-86-113z"
     fill="#9d1616" stroke="${amber}" stroke-width="10"/>
  <path d="M64 84h114v71H64z" fill="${navy}"/>`)
await text('FIRE',white,70,300,99,30)
await text('14',white,77,344,87,60)
await text('RESCUE',white,67,417,113,23)
await text('E 14',white,268,287,231,92)
await text('FIRE RESCUE',amber,270,405,231,35)

// LED route box, side identification and small technical markings.
svg(512,256,512,128,'<rect x="2" y="5" width="508" height="118" fill="#101318" rx="20"/>')
await text('04',amber,533,289,86,65)
await text('CENTRAL',amber,650,296,348,50)
await text('CITY TRANSIT',white,526,407,467,51)
await text('100% ELECTRIC',white,548,474,416,25)
await text('4 × 4',white,18,536,219,69)
await text('E 82',navy,277,526,204,59)
await text('ELECTRIC',navy,277,595,204,27)
await text('K W  8 1 5',navy,528,532,427,81)
await text('R 420',white,15,669,208,59)
await text('ELECTRIC',white,15,741,208,21)
await text('OPERATIONS',navy,266,682,203,39)
await text('P-41  8202',navy,266,729,203,30)
svg(512,640,512,128,`<path fill="${navy}" d="M12 103L88 12h71l-26 31h-31L52 103z"/>
  <path fill="#eb931f" d="M62 103h67l44-53h-66l-20 22h27l-11 13H76z"/>`)
await text('VOLT',navy,706,664,296,77)

// Fire apparatus tailgate chevrons. The amber stripes continue over the
// hatch, while the lamps, latches and hinges are separate physical details.
svg(0,768,1024,256,`<rect width="1024" height="256" fill="#c82825"/>`+
  Array.from({length:6},(_,i)=>`<path fill="none" stroke="${amber}" stroke-width="59"
    d="M${-180+i*139} -30l242 161-242 160"/>`).join(''))
// Original fictional motor registry for the station. Each row has one
// stamped place name, two mounting points, a mountain and a small tab.
// The two motorcycle stamps are squarer than the passenger-car format.
const plateNumbers = ["KVT 519","TMR 281","NCS 453","HPC 026","S 1199","MC 1042",
                      "P 4517","B 2804","RT 420","E 14","FP 082","EX 187"]
for (const [index, number] of plateNumbers.entries()) {
  const x = 1024 + 256 * (index%4)
  const y = Math.floor(index/4)*128
  const commercial = index >= 6
  const ink = index === 9 ? '#881c21' : commercial ? '#173b2c' : '#113d60'
  const upper = commercial ? '#33624c' : '#1b506f'
  const bike = index === 4 || index === 5
  svg(x,y,256,128,`<rect x="1" y="1" width="254" height="126" rx="11" fill="#f1f0e6"/>
    <path fill="#ccdcd9" d="M8 84L51 26l18 24 31-33 21 20 24-20 27 29 14-8 21 23 15-12 25 33v29H8Z"/>
    <path fill="none" stroke="${upper}" stroke-width="3" d="M6 32H250M6 102H250"/>
    <path fill="${upper}" d="M6 102H250V111Q250 122 240 122H17Q6 122 6 111Z"/>
    <rect x="5" y="5" width="246" height="118" rx="8" fill="none" stroke="#78929b" stroke-width="3"/>
    <rect x="215" y="10" width="29" height="17" rx="1" fill="#eca833"/>
    <g fill="#494e51" stroke="white"><circle cx="49" cy="19" r="4"/><circle cx="207" cy="19" r="4"/></g>`)
  await text('N O R T H L A N D',upper,x+64,y+12,128,15)
  await text(number,ink,x+15,y+39,226,56)
  await text(commercial?'FLEET':bike?'CYCLE':'ELECTRIC',white,x+85,y+106,86,11)
}
// The lower half is shared between the cab displays, service panels,
// transit markings and rear equipment. Coordinates are stable in Rust.
svg(1024,384,512,160,`<rect width="512" height="160" fill="#10191e" rx="10"/>
<path fill="none" stroke="#718591" stroke-width="4" d="M10 145V15H502V145H10Z"/>
<path d="M168 37H350M169 70H351" stroke="#30434a" stroke-width="4"/>
<path d="M160 32H341" stroke="#57d3b6" stroke-width="5"/>
<g fill="none" stroke-width="11"><path stroke="#8ae3bf" d="M50 116A50 50 0 1 1 125 116"/>
<path stroke="#64badd" d="M388 116A50 50 0 1 1 462 116"/></g>`)
await text('EV',white,1089,450,44,28)
await text('DRIVE','#77ddc2',1228,443,109,30)
await text('READY',white,1200,488,169,21)
await text('kW',white,1425,450,46,28)
svg(1536,384,512,160,`<rect width="512" height="160" rx="8" fill="#282e34"/>
<path d="M0 110L86 86L173 150L265 18L442 107L512 55M85 160L206 0M337 160L460 0" fill="none" stroke="#556167" stroke-width="13"/>
<path d="M0 110L86 86L173 150L265 18L442 107" fill="none" stroke="#4ab6ee" stroke-width="7"/>
<circle cx="442" cy="107" r="12" fill="#ffb330"/>
<path d="M149 140L181 149L158 117Z" fill="#f0f2ef"/>`)
svg(1024,544,512,128,`<rect width="512" height="128" fill="#1a252b" rx="9"/>
<path stroke="#f4cc52" stroke-width="6" d="M10 21H502M10 111H502"/>`)
await text('KEEP CLEAR',white,1072,581,415,57)
svg(1536,544,512,128,`<rect width="512" height="128" fill="#e8e5db" rx="12"/>
<path d="M10 0L78 128H128L60 0ZM120 0L188 128H238L170 0Z" fill="#edb22d"/>`)
await text('WIDE TURNS',navy,1772,572,267,65)
for(const [i, label] of ['RESCUE','PUMP','MEDIC','ELECTRIC'].entries()) {
  svg(1024+256*i,672,256,96,`<rect width="256" height="96" rx="6" fill="#1d2b32"/><rect x="6" y="5" width="244" height="86" rx="4" fill="none" stroke="#8d9ba4" stroke-width="3"/>`)
  await text(label,white,1046+i*256,701,211,39)
}
svg(1024,768,512,256,`<rect width="512" height="256" fill="#212832" rx="8"/>
<rect x="6" y="5" width="500" height="246" fill="none" stroke="#b7c2c8" stroke-width="6"/>
<path d="M41 112H471M41 133H317M41 154H438M41 175H471M41 196H361M41 217H388" stroke="#aeb9bf" stroke-width="9"/>
<path d="M402 89L433 27L464 89Z" fill="#f7bb53"/>
<path d="M438 45L423 66H435L429 80L447 60H434Z" fill="#223345"/>`)
await text('SERVICE ACCESS',white,1063,806,346,40)
svg(1536,768,512,256,`<rect width="512" height="256" fill="#193454" rx="9"/>
<path d="M0 17H512M0 238H512" stroke="#e6edec" stroke-width="4"/>
<circle cx="92" cy="124" r="67" fill="none" stroke="#80e5b2" stroke-width="12"/>
<path d="M103 74L68 133H95L86 175L122 116H96Z" fill="#90e5b4"/>`)
await text('ZERO',white,1722,825,286,60)
await text('EMISSIONS',white,1725,901,284,37)
await sharp({create:{width:2048,height:1024,channels:4,background:'#0000'}})
  .composite(layers).png({palette:true,colors:180}).toFile(resolve(art,'vehicle-trim.png'))
