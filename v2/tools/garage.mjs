// Rebuild the small screen-print sheet for the open service cabinet.
// Run node v2/tools/garage.mjs. See bevy/charger/garage for the UV rectangles.
import { resolve } from 'node:path'
import sharp from 'sharp'

const art = resolve(import.meta.dirname, '../art')
const fontfile = resolve(art, 'Lato-Bold.ttf')
const atlas = []
const paper = '#e4e6dd'
const dark = '#142633'
const green = '#16806e'
const yellow = '#ffbd33'

function plate(left, top, w, h, background, svg = '') {
  const base = '<svg xmlns="http://www.w3.org/2000/svg" width="' + w + '" height="' + h + '">' +
    '<rect width="100%" height="100%" fill="' + background + '"/>' + svg + '</svg>'
  atlas.push({ left, top, input: Buffer.from(base) })
}

async function label(text, color, left, top, width, height, fit = 'fill') {
  const input = await sharp({ text: {
    text: '<span foreground="' + color + '">' + text + '</span>', fontfile,
    font: 'Lato Bold 104', rgba: true,
  } }).resize(width, height, { fit, background: '#0000' }).png().toBuffer()
  atlas.push({ left, top, input })
}

// The barcodes are cosmetic. The game holds authoritative part identity.
function stripes(x, y, width, h, seed) {
  const out = []
  let pos = 0
  while (pos < width - 4) {
    seed = seed * 16807 % 2147483647
    const w = seed % 4 + 1
    out.push('<rect fill="' + dark + '" x="' + (x + pos) + '" y="' + y + '" width="' + w + '" height="' + h + '"/>')
    pos += w + seed % 3 + 1
  }
  return out.join('')
}

for (const [head, letter] of ['A', 'B'].entries()) {
  for (const [v, [paperColor, word]] of [[dark, 'OUTPUT'], [green, 'NEW'], ['#b1322a', 'FAULT']].entries()) {
    const x = head * 256 + (v === 1 ? 512 : 0)
    const y = v === 2 ? 640 : 0
    plate(x, y, 256, 96, paperColor,
      '<rect x="94" y="44" width="148" height="40" fill="' + paper + '"/>' +
      '<path d="M77 12V84" stroke="#d9eadf" opacity=".55" stroke-width="2"/>')
    await label(letter, '#fffdf2', x + 10, y + 14, 56, 65)
    await label(word, '#fffdf2', x + 96, y + 12, 116, 24)
    if (v === 2) await label('!', yellow, x + 227, y + 9, 10, 28)
  }
}

for (const [j, term] of ['AUX', 'DISPLAY', 'READER', 'LEAD', 'POWER 1', 'POWER 2', 'POWER 3', 'CABINET'].entries()) {
  const x = j === 7 ? 0 : j % 4 * 256
  const y = j === 7 ? 736 : j < 4 ? 96 : 192
  if (y === 192) {
    // Individual power drawer numbers and condition windows. The smaller
    // paper section remains legible on the casing when the panel is dark.
    plate(x, y, 184, 96, paper, stripes(84, 51, 94, 30, j * 113 + 99) +
      '<path d="M0 0h74v96H0z" fill="' + dark + '"/>' +
      '<path d="M4 4h66v88H4z" fill="none" stroke="#678581" stroke-width="2"/>')
    await label(term.slice(-1), '#fafff2', x + 15, y + 14, 44, 68, 'contain')
    await label('POWER', dark, x + 83, y + 14, 92, 29)
    const [flag, paint] = [['NEW', green], ['HOT', '#bb551e'], ['TRIP', '#a62a20']][j - 4]
    plate(x + 184, y, 72, 44, paint)
    await label(flag, '#fff9eb', x + 189, y + 10, 62, 24)
    continue
  }
  plate(x, y, 256, 96, paper, stripes(13, 50, 224, 32, j * 113 + 99) +
    '<path d="M182 9h62v33h-62z" fill="' + dark + '"/>')
  await label(term, dark, x + 15, y + 12, 142, 27, term === 'AUX' ? 'contain' : 'fill')
  await label('QC', paper, x + 192, y + 14, 41, 22)
}

plate(184, 236, 72, 52, '#0c2330')
await label('LOAD', '#c4e7e8', 188, 246, 64, 32)
plate(440, 236, 30, 52, '#f49b44')
plate(470, 236, 42, 28, '#172832', [
  '<circle cx="10.5" cy="14" r="6.5" stroke="#fcba60" stroke-width="3" fill="none"/>',
  '<path d="M31.5 6v16" stroke="#63dfbd" stroke-width="4"/>',
].join(''))
plate(470, 264, 42, 24, dark)
await label('OFF', paper, 474, 269, 34, 14)
plate(696, 236, 72, 52, '#956023')
await label('WORN', '#fff9eb', 700, 249, 64, 26)

plate(768, 192, 256, 96, dark, '<path d="M206 21l30 27-30 27z" fill="' + yellow + '"/>')
await label('FILTER', paper, 783, 221, 165, 40)

for (const [j, [word, background]] of [['RETURNS', '#a0452c'], ['SPARES', '#07796d'], ['SHIELD', dark], ['SWIVEL', '#138a82']].entries()) {
  plate(j * 256, 288, 256, 96, background, '<rect x="4" y="4" width="248" height="88" rx="8" fill="none" stroke="' + paper + '" stroke-width="3"/>')
  await label(word, paper, j * 256 + 17, 314, 222, 44)
}

plate(0, 384, 256, 256, '#babfb9', [
  '<path d="M128 18 244 226H12Z" stroke="' + dark + '" fill="' + yellow + '" stroke-width="13" stroke-linejoin="round"/>',
  '<path d="M125 76h31l-30 54 34-7-56 81 13-50-27 6z" fill="' + dark + '"/>',
].join(''))

plate(256, 384, 96, 96, '#263744', [
  '<g transform="scale(.375)"><circle cx="128" cy="128" r="113" fill="none" stroke="#a6b4b3" stroke-width="4"/>',
  '<path d="M63 70h135l-46 92 27-62H90zm45 38h54l-49 85 11-59h-28z" fill="#d9e8de"/></g>',
].join(''))

// Exploded illustration in the inside pocket. The face arrows match the
// marks on the runners. The coloured arc follows motion::gauge_angle.
function dial(t) {
  const a = (0.5 - t) * 3.8
  return (210 - 25 * Math.sin(a)) + ' ' + (70 - 25 * Math.cos(a))
}
const dialArcs = [[0, 0.58, '#d88d21'], [0.58, 0.84, '#1d926a'], [0.84, 1, '#cd4530']]
plate(256, 480, 256, 160, '#e9e7d7', [
  '<rect x="5" y="5" width="246" height="150" stroke="#617173" fill="none" stroke-width="1.5"/>',
  '<path d="M5 5h246v24H5Z" fill="#263744"/>',
  '<path d="M16 11h5v12h-5zm9 0h5v12h-5z" fill="#60d7b0"/>',
  '<g fill="none" stroke="#2f4247" stroke-width="2.2" stroke-linejoin="round">',
  '<path d="M144 36v67m-32-57v67m-50 16 86-28m-41 10 25 12" stroke-dasharray="4 4"/>',
  '<path d="m17 65 83-27 52 14v56l-83 27-52-14z" fill="#cad3c9"/>',
  '<path d="m69 79 83-27M17 65l52 14v56M91 78l53-17v38l-53 17z" fill="#799195"/>',
  '<path d="m95 84 45-14m-45 21 45-14m-45 21 45-14m-45 21 45-14" stroke="#344b51"/>',
  '<path d="m38 62 54-18 36 10-54 18Z" fill="#64797a"/>',
  '<path d="m10 74 50 13v59l-50-14z" fill="#fffcee"/>',
  '<path d="m16 90 37 10m-37 5 37 10" stroke-width="5"/>',
  '<ellipse cx="34" cy="119" rx="11" ry="12" fill="#6c8585"/>',
  '<path d="M34 119h-5q-8 0-8 9v17" stroke-width="7"/>',
  '<path d="M89 131l38-13m-8-2 9 2-6 8" stroke="#196456" stroke-width="3"/>',
  '<circle cx="210" cy="70" r="15" fill="#728185"/>',
  '<path d="m207 67 18-12-12 18z" fill="#263744"/>',
  '<path d="M168 35v114m8-57h65M177 118h64m-64 4h64" stroke="#738482" stroke-width="1.5"/>',
  '<path d="M181 103h18l-9 12zm0 33h18l-9-12zm38 0h18l-9-12zm0-33h18l-9 12z" fill="#d5912b"/>',
  '</g>',
  ...dialArcs.map(([a, b, shade]) => '<path d="M' + dial(a) + 'A25 25 0 0 1 ' + dial(b) + '" fill="none" stroke="' + shade + '" stroke-width="9"/>'),
].join(''))
await label('CASSETTE', '#f9f5e8', 293, 490, 92, 14)
await label('ALIGN', dark, 439, 619, 53, 10)

// Compact calibration stamp on the rack handles.
plate(352, 384, 160, 96, '#283538', [
  '<path d="M5 5h150v86H5Z" stroke="#90a59f" stroke-width="2" fill="none"/>',
  '<path d="M14 16h29v26H14Z" fill="#449882"/>',
  '<path d="m18 27 9 9 13-16" stroke="#faf9eb" stroke-width="5" fill="none"/>',
  ...[0, 1, 2].map(i => '<path d="M14 ' + (51 + 12 * i) + 'h132" stroke="#97a6a3" stroke-width="4" stroke-dasharray="16 4 8 4"/>'),
].join(''))
await label('QA', paper, 404, 400, 74, 26)

// Perforated metal uses a bright lower lip and a deep upper shadow. The
// large cooling fans and the pulls in front of it are independent meshes.
plate(512, 384, 512, 192, '#526574', [
  '<defs><pattern id="vents" patternUnits="userSpaceOnUse" width="24" height="24">',
  '<path d="M0 0h24v24H0Z" fill="#77888a"/>',
  ...[[6, 6], [18, 18]].flatMap(([x, y]) => [
    '<circle cx="' + x + '" cy="' + (y + 1.3) + '" r="5.8" fill="#adb6b4"/>',
    '<circle cx="' + x + '" cy="' + (y - 0.9) + '" r="5.9" fill="#3a4a50"/>',
    '<circle cx="' + x + '" cy="' + y + '" r="5.4" fill="#15252e"/>',
  ]),
  '</pattern></defs><rect width="100%" height="100%" fill="url(#vents)"/>',
].join(''))

// Silkscreen and signal traces behind the separately modelled components.
const traces = []
for (let i = 0; i < 46; ++i) {
  const x = 8 + i * 11
  const y = 18 + (i * 23) % 79
  const edge = i % 4 < 2 ? 1 : -1
  traces.push('<g transform="translate(' + x + ' ' + (i % 2 ? 252 : 4) + ') scale(' + edge + ' ' + (i % 2 ? -1 : 1) + ')">' +
    '<path fill="none" stroke="' + (i % 7 ? '#65a58a' : '#abbc7b') + '" stroke-width="2" d="M0 0v' + y + 'l24 22v58"/>' +
    '<circle cy="' + y + '" r="3" fill="#d4b677"/>' +
    '<path d="M-4 5h8v6h-8z" fill="#b7c4aa"/></g>')
}
for (let j = 0; j < 80; ++j) {
  const x = (j * 89 + 11) % 498, y = (j * 169 + 16) % 241
  traces.push('<rect x="' + x + '" y="' + y + '" width="11" height="5" fill="#302f2a" stroke="#97ae9c" stroke-width="1"/>')
}
// Printed package outlines and solder lands surround the raised lids.
// These centres follow the through-holes and sockets in garage/rack.rs.
for (const [x, y, w, h] of [[180, 113, 166, 101], [330, 77, 111, 68], [332, 144, 105, 61], [60, 64, 73, 47]]) {
  traces.push('<g transform="translate(' + (x - w / 2) + ' ' + (y - h / 2) + ')">' +
    '<rect width="' + w + '" height="' + h + '" fill="#124b41" stroke="#adc4ae" stroke-width="1.4"/>' +
    '<rect x="3" y="3" width="' + (w - 6) + '" height="' + (h - 6) + '" fill="none" stroke="#d1ceb1" stroke-width="6" stroke-dasharray="3.5 3"/>' +
    '<path d="M0 0h11L0 10z" fill="#ffd66d"/></g>')
}
for (let i = 0; i < 5; ++i) {
  traces.push('<circle cx="' + (120 + i * 35) + '" cy="36" r="15" fill="#123c3f" stroke="#afcebd" stroke-width="2"/>')
}
for (let i = 0; i < 3; ++i) {
  traces.push('<path d="M' + (56 + i * 134) + ' 223v-37h116v37m-74 10h32" fill="none" stroke="#b5d6c8" stroke-width="2"/>')
}
plate(512, 576, 512, 256, '#116255', traces.join(''))

// Model identifiers and inspection labels share one strip in the atlas.
for (const [i, caption] of ['AC', 'TWIN', 'STACK', 'FLOW', 'MEDIA', 'MCS', 'CTRL', 'I/O', 'FAN'].entries()) {
  const x = 256 + i * 64
  plate(x, 832, 64, 32, dark, '<path d="M0 0h5v32H0z" fill="' + (i === 3 ? '#66bbef' : '#62d6b0') + '"/>')
  await label(caption, '#e9f4ed', x + 9, 838, 51, 20, 'contain')
}

// Glyph strip for the real physical serial printed on every cassette.
for (const [i, glyph] of Array.from('0123456789AB-').entries()) {
  const x = i * 64
  plate(x, 864, 64, 96, paper)
  if (glyph === '-') {
    plate(x + 10, 906, 44, 12, dark)
  } else {
    await label(glyph, dark, x + 7, 874, 50, 76)
  }
}

// The LCD is drawn from this sheet too. Its digits and graph change
// with the work order, independently of the static printed nameplate.
const lcd = '#0c2330'
const mint = '#5bf3bc'
const blue = '#5adef7'
const red = '#ff7560'
for (const [word, x, y, w, h, ink] of [
  ['STARTUP', 256, 736, 256, 48, '#e4fbff'],
  ['LOAD TEST', 256, 784, 256, 48, '#e4fbff'],
  ['DIAGNOSTIC', 0, 832, 256, 32, '#e4fbff'],
  ['PASSED', 832, 832, 192, 64, mint],
  ['FAILED', 832, 896, 192, 64, red],
  ['kW', 440, 960, 80, 64, blue],
  ['%', 520, 960, 80, 64, blue],
]) {
  plate(x, y, w, h, lcd)
  await label(word, ink, x + 6, y + 4, w - 12, h - 8)
}
for (let i = 0; i < 10; ++i) {
  plate(i * 44, 960, 44, 64, lcd)
  await label(String(i), '#effffe', i * 44 + 3, 962, 38, 60)
}
plate(600, 960, 120, 64, lcd, '<rect x="3" y="3" width="114" height="58" rx="9" fill="#104353" stroke="' + blue + '" stroke-width="3"/>')
await label('SIM', blue, 618, 976, 83, 32)
for (const [index, color] of [lcd, '#264755', blue, mint, red, '#effffe'].entries()) {
  plate(720 + index * 18, 960, 18, 64, color)
}
for (const [i, [stroke, path]] of [
  [mint, 'M16 33l10 10 23-24'], [red, 'M20 20l24 24M44 20 20 44'],
  [blue, 'M6 34h12l6-14 10 21 6-12h16'],
].entries()) {
  plate(832 + i * 64, 960, 64, 64, lcd,
    '<g fill="none" stroke="' + stroke + '" stroke-width="5" stroke-linecap="round" stroke-linejoin="round">' +
    '<circle cx="32" cy="32" r="28"/><path d="' + path + '"/></g>')
}

await sharp({ create: { width: 1024, height: 1024, channels: 4, background: dark } })
  .composite(atlas).png({ compressionLevel: 9 })
  .toFile(resolve(art, 'charger/service.png'))

// Screen prints on the distribution deck and the reverse of its door.
// Four columns on a 64 px baseline, with padding for mipmapped close-ups.
atlas.length = 0
const bone = '#faf5df'
const teal = '#1d645e'
const orange = '#ed9a2f'
const slate = '#21313a'
const stock = '#dadcd1'
for (const [row, words] of [
  ['INCOMING', 'AUXILIARY', 'DC OUTPUT', 'BOND'],
  ['P1', 'P2', 'P3', 'BUS'],
  ['MAIN', 'AUX', 'FAN', 'PE'],
  ['LIQUID LOOP', 'MEDIA I/O', 'OUT  A', 'OUT  B'],
  ['PUMP', 'RETURN', 'SUPPLY', 'DATA'],
  ['ON', 'STANDBY', 'TRIP', 'FUSES'],
].entries()) {
  for (const [col, word] of words.entries()) {
    const x = 256 * col, y = row * 64
    const bg = row === 1 ? stock : row === 5 ? [teal, slate, '#a02f29', slate][col] : slate
    const ink = row === 1 ? dark : bone
    plate(x, y, 256, 64, bg,
      '<rect x="4" y="4" width="248" height="56" rx="5" fill="none" stroke="' + ink + '" stroke-opacity=".38" stroke-width="2"/>')
    await label(word, ink, x + 12, y + 11, 232, 42, 'contain')
  }
}
for (const [i, [series, kw, channels, color]] of [
  ['COMPACT', 50, '2  PWR     /     A + B', '#bb6736'],
  ['STACK', 150, '3  PWR     /     A + B', teal],
  ['FLOW', 350, '3  PWR     /     LIQ', '#186a93'],
  ['MEDIA', 100, '3  PWR     /     A', '#655779'],
  ['MCS', 1000, '3  PWR     /     LIQ   A', '#ac393c'],
].entries()) {
  // Pack five model-specific diagrams into the existing 1024 px atlas.
  const start = atlas.length
  const x = 0
  plate(x,384,256,128,stock,
    '<rect width="256" height="43" fill="'+color+'"/>'+stripes(149,52,93,38,189+i))
  await label(series, bone, x+11,392,234,28,'contain')
  await label(kw+' kW', dark,x+9,438,130,32,'contain')
  await label(channels,dark,x+7,481,241,23,'contain')
  const y = 512
  const paths = kw === 50 ? [66,190] : [50,128,206]
  const outlets = kw === 100 || kw === 1000 ? [128] : [70,186]
  plate(x,y,256,320,bone,
    '<rect width="256" height="49" fill="'+slate+'"/>'+
    '<rect x="8" y="56" width="240" height="255" fill="#e3e4da"/>'+
    '<path stroke="'+slate+'" stroke-width="4" fill="none" d="M128 69v22M'+paths[0]+' 91H'+paths.at(-1)+
    ' M'+paths[0]+' 207H'+paths.at(-1)+'"/>'+
    paths.map(p=>'<path stroke="'+slate+'" stroke-width="4" d="M'+p+' 90v116"/>'+
    '<rect x="'+(p-30)+'" y="121" width="60" height="59" rx="6" fill="'+color+'"/>').join('')+
    outlets.map(p=>'<path stroke="'+slate+'" stroke-width="4" d="M'+p+' 207v30"/>'+
      '<circle cx="'+p+'" cy="261" r="27" fill="'+slate+'"/>').join(''))
  await label(series + '   /   '+kw, bone, x+9, y+10,238,29,'contain')
  for(const [j,p] of paths.entries()) await label('P'+(j+1),bone,x+p-23,y+138,46,25,'contain')
  for(const [j,p] of outlets.entries()) await label(j===0?'A':'B',bone,x+p-13,y+247,26,28,'contain')
  const tiles = atlas.splice(start).map(tile => ({ ...tile, top: tile.top - 384 }))
  const card = await sharp({ create: { width: 256, height: 448, channels: 4, background: bone } })
    .composite(tiles).png().toBuffer()
  const input = await sharp(card).resize(204, 448, {fit:'fill'}).png().toBuffer()
  atlas.push({ left: 204*i, top: 384, input })
}
for(const [i,word] of ['MODULE GUARD', 'POWER BAY'].entries()) {
  const x=512*i
  const stripes=Array.from({length:7},(_,j)=>'<path d="M'+(j*82-32)+' 22l26-24h48l-27 24z"/>').join('')
  plate(x,832,512,96,yellow,
    '<g fill="'+slate+'">'+stripes+'</g><rect x="0" y="22" width="512" height="74" fill="'+slate+'"/>')
  await label(word, bone,x+14,844+22,484,50,'contain')
}
plate(0,928,512,96,dark,'<path stroke="'+orange+'" stroke-width="5" d="M8 8H504V88H8Z" fill="none"/>')
await label('LIFT', yellow,83,946,238,60,'contain')
plate(351,936,122,80,dark,'<path d="M25 62L61 19l36 43" fill="none" stroke="'+yellow+'" stroke-width="15"/>')
plate(512,928,256,96,stock,stripes(11,7,234,53,378))
await label('QC    02   047',dark,521,993,238,24,'contain')
plate(768,928,256,96,yellow,
  '<path d="M51 8L98 87H5z" fill="none" stroke="'+dark+'" stroke-width="7"/>'+
  '<path d="M48 32h16L52 50h12L39 78l7-21H35z" fill="'+dark+'"/>')
await label('DC',dark,113+768,949,128,52,'contain')
await sharp({create:{ width:1024,height:1024,channels:4,background:slate }})
  .composite(atlas).removeAlpha().png({compressionLevel:9})
  .toFile(resolve(art,'charger/distribution.png'))
