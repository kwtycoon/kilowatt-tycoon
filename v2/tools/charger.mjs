// Rebuild the one shared charger texture with "node tools/charger.mjs" from v2.
// Pixel rectangles correspond to the UV layout in bevy/charger.rs.
import { mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import sharp from 'sharp'

const art = resolve(import.meta.dirname, '../art')
const fontfile = resolve(art, 'Lato-Bold.ttf')
const atlas = []
const sprite = (x, y, w, h, svg) => atlas.push({
  left: x, top: y, input: Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}">${svg}</svg>`),
})
async function label(text, color, x, y, w, h, fit = 'fill') {
  const caption = sharp({text: {
    text: `<span foreground="${color}">${text}</span>`,
    rgba: true, fontfile, font: 'Lato Bold 90',
  }})
  const input = await caption.resize(w, h, { fit, background: '#0000' }).png().toBuffer()
  atlas.push({ left: x, top: y, input })
}

// Independent digits also support large fleet depots with more than eight pads.
for(let i=0; i<10; ++i)
  await label(String(i), '#17161a', 64*i+5, 6, 54, 84, 'contain')

for(const [i, power] of ['11.5 kW AC','50 kW DC','150 kW DC','350 kW DC','100 kW DC'].entries()) {
  const x = i===4 ? 768 : 256*i
  const y = i===4 ? 0 : 96
  sprite(x,y,256,96,`
    <path fill="#a92620" d="M4 4h66L56 36H38l12 11-37 43 10-31H5l18-30H0z"/>
    <path fill="#fcf6e6" d="M32 9h18L28 35h10L17 59l5-18H12z"/>
    <rect x="74" y="58" width="176" height="4" rx="2" fill="#a92620"/>`)
  await label('<i>QUICK</i>','#a92620',x+75,y+3,106,23)
  await label('<i>CHARGE</i>','#a92620',x+75,y+31,133,23)
  await label(power, '#24242b',x+75,y+68,121,21)
}
const pages = [
  ['Ready', '#52edc4', 'Connect vehicle', 'Tap to begin'],
  ['Charging', '#57c2ff', 'Plug locked', 'Session active'],
  ['Offline', '#ff714b', 'Unavailable', 'Service required'],
  ['Service', '#ffbd36', 'Maintenance', 'Please wait'],
]
for(const [i, [title,color,detail,caption]] of pages.entries()){
  const x = i*256
  sprite(x,192,256,192,`
    <defs><linearGradient id="lcd" x1="0" y1="0" x2=".3" y2="1">
      <stop stop-color="#274966"/><stop offset="1" stop-color="#081729"/>
    </linearGradient></defs>
    <rect width="256" height="192" fill="url(#lcd)"/>
    <rect width="256" height="6" fill="${color}"/>
    <path d="M14 44h228" stroke="#567390" stroke-width="2"/>
    <g stroke="white" stroke-width="5"><path d="M213 33v-5M221 33v-10M229 33v-15M237 33v-20"/></g>
    <circle cx="55" cy="98" r="35" fill="#132836" stroke="${color}" stroke-width="6"/>
    <path fill="${color}" d="${i===2 ? 'M49 77h12l-2 27h-8zm0 32h12v11H49z' : 'M55 74h16L57 94h15l-25 30 6-22H39z'}"/>
    <rect x="14" y="151" width="228" height="30" rx="6" fill="${color}"/>
    <path d="M0 0h230L0 101z" fill="#fff" opacity=".05"/>`)
  await label('QUICK CHARGE','#cfe7ff',x+14,208,122,15)
  await label(title, '#ffffff',x+105,260,128,31,'contain')
  await label(detail,'#adc8e3',x+105,304,128,15,'contain')
  await label(caption, '#061728',x+45,350,166,16,'contain')
}

sprite(0,384,128,128,`
  <rect width="128" height="128" fill="#191c24"/>
  <g fill="none" stroke="#fff" stroke-width="6" stroke-linecap="round">
  <rect x="16" y="34" width="52" height="62" rx="7" transform="rotate(-12 42 65)"/>
  <path d="M14 57l48-10M80 53q8 10 0 20M90 43q16 20 0 40M100 33q24 30 0 60"/>
  </g>
  <circle cx="64" cy="115" r="4" fill="#56efcb"/>`)
sprite(128,384,256,128,`
  <rect width="256" height="128" fill="#e6e2d9"/>
  <rect x="3" y="3" width="250" height="122" fill="none" stroke="#27292b" stroke-width="5"/>
  <path d="M20 70l29-54 28 54z" fill="#f8b91d" stroke="#232327" stroke-width="4"/>
  <path d="M48 33h9L46 46h10L42 62l4-12h-8z" fill="#16161b"/>
  ${Array.from({length:65},(_,j)=>`<path d="M${14+j*3.46} 88v25" stroke="#201c24" stroke-width="${j%3+1}"/>`).join('')}`)
await label('CAUTION','#17181a',222,405,135,23)
await label('Service access only','#17181a',222,437,139,15)
// Instruction plate below the reader. Each drawing is large enough to be
// legible from the same camera that shows the customer's hand on the grip.
sprite(384,384,384,128,`
  <rect x="2" y="2" width="380" height="124" rx="10" fill="#162838"/>
  <g fill="none" stroke="#53626e" stroke-width="2">
    <path d="M128 12v104M256 12v104"/>
  </g>
  <g stroke="#f8f3e6" stroke-width="5" fill="none" stroke-linejoin="round" stroke-linecap="round">
    <g transform="rotate(-20 64 50)"><rect x="33" y="29" width="56" height="38" rx="6"/><path d="M34 39h52M40 58h10"/></g>
    <path d="M93 26q11 9 0 18M101 19q19 17 0 32"/>
    <path d="M166 32h38v19q0 14-19 14t-19-14ZM176 20v12m18-12v12m-9 34v10h15"/>
    <rect x="287" y="26" width="58" height="36" rx="5"/><path d="M351 38v11"/>
  </g>
  <path d="M296 34h36v20h-36z" fill="#39dba9"/>`)
for(const [i,word] of ['TAP','PLUG IN','CHARGE'].entries())
  await label(word,'#e2e8e3',403+128*i,469,90,23,'contain')

// Diamond mesh behind the cooling louvers and the recessed top vents.
sprite(768,384,256,128,`
  <defs><pattern id="mesh" patternUnits="userSpaceOnUse" width="12" height="12">
    <rect width="12" height="12" fill="#393f41"/>
    <path d="M0 6l6-6 6 6-6 6z" fill="#10151a"/><path d="M1 7l5 5 5-5" stroke="#6c7172" fill="none"/>
  </pattern></defs><rect width="256" height="128" fill="url(#mesh)"/>`)

// Transparent white glyphs are tinted on the instrument and the pavement.
for(let i=0;i<10;++i)
  await label(String(i),'#ffffff',64*i+6,519,52,82,'contain')
sprite(640,512,64,96,'<circle cx="32" cy="81" r="9" fill="white"/>')
sprite(704,512,64,96,'<rect width="64" height="96" fill="white"/>')
sprite(768,512,256,96,`
   <path fill="#b52622" d="M7 3h69L58 37H43l11 12L8 93l11-34H4l18-29H2z"/>
   <path fill="#fcf6e6" d="M34 9h18L30 35h10L17 59l5-18H12z"/>`)
await label('<i>QUICK</i>', '#962129',853,520,124,31)
await label('<i>CHARGE</i>', '#962129',853,560,161,37)

// Active sessions leave two clear fields for the dispatch power, delivered
// kWh and the actual fraction of this driver's order. No baked-in numbers.
const slate = (tone) => `
  <defs><linearGradient id="glass" x1=".12" y1="0" x2=".65" y2="1">
    <stop stop-color="#153954"/><stop offset="1" stop-color="#061827"/>
  </linearGradient></defs>
  <rect width="256" height="192" fill="url(#glass)"/>
  <path d="M0 0h256v4H0z" fill="${tone}"/>
  <circle cx="21" cy="24" r="6" fill="${tone}"/>
  <g stroke="#c3d8e7" stroke-width="4"><path d="M215 31v-5M222 31v-9M229 31v-13M236 31v-17"/></g>
  <path d="M14 43h228" stroke="#506478" stroke-width="1"/>`
sprite(0,608,256,192,`${slate('#62d9ff')}
  <rect x="15" y="159" width="226" height="16" rx="4" fill="#224058"/>
  <path d="M0 0h192L0 109z" fill="white" opacity=".036"/>`)
await label('CHARGING','#88e1ff',34,623,123,18)
await label('kW','#d5eaff',180,679,47,29,'contain')
await label('kWh delivered','#9fc7e2',122,729,109,19,'contain')
for(const [i, [title, detail, below, tone]] of [
  ['Connected', 'Waiting for power', 'Plug locked', '#ffc238'],
  ['Connecting', 'Insert the plug', 'Vehicle check', '#81d5fe'],
  ['Stopped', 'Return the plug', 'Session ended', '#97dceb'],
  ['Reserved', 'Driver arriving', 'Bay assigned', '#53dfc8'],
].entries()) {
  const x=(i+1)%4*256, y=i===3?800:608
  sprite(x,y,256,192,`${slate(tone)}<rect x="16" y="150" width="224" height="30" rx="6" fill="${tone}"/>`)
  await label('QUICK CHARGE','#c6daea',x+33,y+16,119,16)
  await label(title,'#ffffff',x+16,y+58,224,36,'contain')
  await label(detail,'#c0d6e9',x+16,y+106,224,23,'contain')
  await label(below,'#061728',x+16,y+156,224,16,'contain')
}
// The rear equipment plate uses a small process diagram and serial block.
sprite(256,800,256,192,`
  <rect width="256" height="192" rx="8" fill="#dde0df"/>
  <path d="M6 8h244v39H6z" fill="#212528"/>
  <g fill="#303438">${Array.from({length:45},(_,i)=>`<path d="M${12+i*5} 146v35" stroke="#232829" stroke-width="${1+(i*7%3)}"/>`).join('')}</g>
  <path d="M13 85h230M13 110h230M13 135h230" stroke="#20272e" stroke-width="2"/>
  <path d="M220 12l20 28h-40z" fill="#f3b451"/>`)
await label('QC   /   DRIVE','#e8e7df',270,816,147,21)
for(const [i, word] of ['CHARGING EQUIPMENT','TYPE   04     /     OUTDOOR','KWT      15   03   04'].entries())
  await label(word,'#292e36',270,859+i*25,199,17)
// White lane stencil and compact nameplate units.
// Spare corner above the stencil. Live figures and bar are on the panel mesh.
sprite(916,800,106,80,`<g transform="scale(.4140625 .4166667)">${slate('#ffba5e')}</g>
  <rect x="6" y="65" width="94" height="8" rx="2" fill="#284558"/>`)
await label('REPAIR','#ffcd81',930,806,45,9)
await label('%','#b0ffdf',989,833,18,17,'contain')
await label('EV','#ffffff',516,805,118,78)
await label('kW AC','#24242b',644,810,174,48,'contain')
await label('kW DC','#24242b',644,866,174,48,'contain')
await label('CHARGING ONLY','#ffffff',518,935,488,49)
sprite(840,800,72,120,`
  <defs><pattern id="punch" patternUnits="userSpaceOnUse" width="8" height="8">
    <circle cx="4" cy="4" r="3.39" fill="#656261"/>
    <circle cx="4" cy="3.65" r="3.08" fill="#0b0c0e"/>
  </pattern></defs>
  <rect width="72" height="120" fill="url(#punch)"/>`)
await mkdir(resolve(art,'charger'), {recursive:true})
await sharp({create:{width:1024,height:1024,channels:4,background:'#0000'}})
  .composite(atlas).png().toFile(resolve(art,'charger/atlas.png'))
