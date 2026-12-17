// Original enamel pins for the in-game collection. From v2, run node tools/awards.mjs.
// Draw at print size, supersample, then keep the alpha edge for both dark and light views.
import { mkdir } from 'node:fs/promises'
import sharp from 'sharp'

const ink = '#121c35'
const gold = 'url(#gold)'
const white = 'url(#white)'
const path = (d, fill = 'none', stroke = ink, width = 4) =>
  `<path d="${d}" fill="${fill}" stroke="${stroke}" stroke-width="${width}"/>`
const disc = (x, y, r, fill, stroke = ink, w = 4) =>
  `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}" stroke="${stroke}" stroke-width="${w}"/>`
const group = (transform, body) => `<g transform="${transform}">${body}</g>`
const repeat = (n, draw) => Array.from({length:n}, (_, i) => draw(i)).join('')
const shine = (x,y,s) => group(`translate(${x} ${y}) scale(${s})`,path('M0 -15 Q2 -2 11 0 Q2 2 0 15 Q-2 2 -11 0 Q-2 -2 0 -15','#fffbd6','none'))
const star = (x,y,s) => group(`translate(${x} ${y}) scale(${s})`,path('M0 -12 L3 -4 12 -3 5 3 7 11 0 7 -7 11 -5 3 -12 -3 -3 -4Z',gold,ink,2.2))
const bolt = path('M4 -25 L-16 3 H-2 L-5 23 17 -7 H3 L9 -25Z',gold,ink,3.5)
const pin = (id, tier, bright, dark, drawing) => ({id,tier,bright,dark,drawing})
const pins = [
  pin('plug',1,'#32eed5','#046879',
    group('rotate(31 128 110)',[
      path('M128 128 V153 Q128 176 96 176 H85','none',ink,19),
      path('M128 128 V153 Q128 176 96 176 H85','none','#bfe8ed',9),
      path('M96 89 V55 Q96 44 105 44 Q114 44 114 54 V89 Z M142 89 V54 Q142 44 151 44 Q160 44 160 54 V89Z',white),
      path('M88 86 V108 Q88 139 114 142 V151 H142 V142 Q168 139 168 108 V86Z',white),
      path('M92 94 H164 V109 Q164 133 140 139 L123 138 Q145 135 148 119 L149 99 H92Z','#96c1dc','none'),
      path('M86 77 H170 Q178 77 178 85 V90 Q178 96 171 96 H85 Q78 96 78 89 V85 Q78 77 86 77Z',white),
      group('translate(128 118) scale(.92)',bolt)
    ].join('')) + shine(70,84,.8) + shine(176,153,.62)),
  pin('lemon',1,'#92e451','#087966',
    path('M136 72 Q137 34 186 42 Q175 80 136 72Z','#95ee79') +
    path('M142 67 L169 51','none','#206f53',4) +
    path('M88 96 L75 50 H56','none',ink,14) + path('M88 96 L75 50 H56','none','#ff7563',6) +
    path('M72 76 H159 L147 170 Q146 180 136 180 H96 Q86 180 85 170Z',white) +
    path('M81 99 Q100 91 118 98 T150 98 L140 171 H92Z',gold,'none') +
    path('M90 103 L96 150','none','#fffabf',6) + disc(109,127,4,'#fffadd','none') +
    disc(154,129,43,'#ffd331') + disc(154,129,35,'#ff9b1e','#fff8ce',5) +
    repeat(8,i=>group(`rotate(${i*45} 154 129)`,path('M154 129 V98 Q163 98 172 105 Z','#ffde3d','#fff8cb',2.8))) +
    disc(154,129,6,'#fffce1','none') + shine(180,81,.9)),
  pin('dino',1,'#ffa16b','#992d57',
    path('M57 146 L46 123 66 124 54 98 77 99 71 72 96 76 104 53 123 69','#ffe67a') +
    path('M64 148 Q58 108 91 78 Q114 53 146 69 L180 80 Q193 85 187 111 L185 121 H129 L146 140 H171 Q165 158 123 157 L112 177 Q77 171 64 148Z','#a2eb7d') +
    path('M71 149 Q63 106 111 76 Q88 105 93 128 Q96 146 110 155 L105 172Z','#4bae7d','none') +
    path('M123 119 H180 L174 134 165 121 156 134 146 121 138 132Z',white,ink,3) +
    disc(120,95,13,white) + disc(124,94,5,ink,ink,2) + disc(171,99,3,ink) +
    path('M112 110 Q86 139 111 142 Q132 140 112 110Z','#56dfff',ink,3) + shine(65,80,.58)),
  pin('bean',1,'#ffbe43','#b3432b',
    path('M94 83 C114 71 84 61 109 46 M127 78 C147 66 118 56 143 41','none','#fff2c9',7) +
    path('M143 103 H179 C201 103 198 145 159 144 H139','none',ink,19) +
    path('M143 103 H179 C201 103 198 145 159 144 H139','none','#fff7e0',10) +
    path('M70 93 Q72 166 103 168 H137 Q167 166 168 93Z',white) +
    path('M72 93 C72 77 166 77 166 93 S72 107 72 93Z','#7c3520') +
    path('M65 163 H179 Q172 178 157 178 H85 Q70 178 65 163Z',gold) +
    group('translate(119 132) rotate(33)',path('M0 -21 C26 -21 26 21 0 21 C-26 21 -26 -21 0 -21Z',gold,ink,3) + path('M0 -18 C-9 0 10 0 0 18','none','#854527',4)) + shine(177,73,.82)),
  pin('baron',2,'#aa94ff','#462194',
    path('M69 142 L56 75 95 102 128 54 161 102 200 75 187 142Z',gold) +
    path('M65 91 L96 115 128 64 160 115 192 91 182 134 H74Z','#e88325','none') +
    path('M128 78 L145 111 128 135 111 111Z','#50eddd') +
    path('M128 86 L128 126 116 111Z','#caffff','none') +
    ['56 75','128 52','200 75'].map(p=>disc(...p.split(' '),9,gold)).join('') +
    path('M75 138 H181 Q189 138 189 149 T181 161 H75 Q67 161 67 149 T75 138Z',gold) +
    path('M80 147 H175','none','#fff9c6',4) + shine(173,60,.76)),
  pin('gigawatts',2,'#47cdff','#2537ad',
    disc(128,111,59,'#184088',white,9) + disc(128,111,47,'#102967','#71eeee',4) +
    repeat(10,i=>group(`rotate(${i*36} 128 111)`,path('M128 64 V71','none','#7ac7ff',4))) +
    group('translate(128 111) scale(2.75)',bolt) +
    path('M54 135 L68 115 H51 M187 113 H204 L190 134','none','#e1ffff',5) + shine(174,66,.84)),
  pin('lab',2,'#bd86ff','#782073',
    path('M107 61 V91 L69 151 Q56 177 84 177 H172 Q200 177 187 151 L149 91 V61Z',white) +
    path('M95 126 Q116 112 134 122 T163 127 L181 157 Q186 168 173 168 H83 Q70 168 76 157Z','#38dfaa',ink,3) +
    path('M91 150 L100 135 M117 93 V75','none','#eaffff',6) +
    path('M107 50 H149 Q160 50 160 59 T149 68 H107 Q96 68 96 59 T107 50Z',gold) +
    disc(123,145,7,'#c6ffb4','none') + disc(149,152,4,'#f7fff8','none') +
    disc(144,111,9,'#55fbcd',ink,3) + disc(175,80,10,'#50fff0',ink,3) + shine(80,83,.94)),
  pin('fleet',3,'#51b4ff','#143c87',
    path('M68 120 H89 V177 H68Z M155 120 H176 V177 H155Z',ink) +
    path('M65 98 H56 V116 M178 98 H188 V116','none',ink,12) +
    path('M65 98 H56 V116 M178 98 H188 V116','none',white,5) +
    path('M65 159 V84 Q65 56 88 56 H154 Q177 56 177 84 V159Z',white) +
    path('M76 113 V92 Q76 82 85 82 H157 Q166 82 166 92 V113Z','#3b7194') +
    path('M85 109 L106 86 H120 L98 109Z M109 109 L130 86 H136 L115 109Z','#6ebecb','none') +
    path('M99 129 H144 M99 139 H144','none',ink,6) +
    path('M66 128 H86 V142 H66 M176 128 H156 V142 H176',gold) +
    path('M61 150 H180 V163 H61Z',white) + disc(168,145,30,'#15c591') +
    path('M154 146 L164 155 183 133','none','#f6fff9',8) + shine(114,48,.64)),
  pin('overload',3,'#ff7364','#8c1b49',
    path('M76 53 L86 79 M160 68 L175 46 M127 41 V70','none','#fff894',7) +
    group('translate(92 111) rotate(63)',path('M-28 -16 H-18 V-44 H-7 V-16 H8 V-44 H18 V-16 H28 V11 Q28 24 7 26 V46 H-7 V26 Q-28 24 -28 11Z',white)) +
    group('translate(166 131) rotate(-116)',path('M-30 -27 H30 V5 Q30 26 8 26 V43 H-8 V26 Q-30 26 -30 5Z',white) + path('M-20 -12 H20','none','#739dc0',7)) +
    group('translate(129 116) scale(1.85)',bolt) +
    path('M92 163 L84 176 M130 170 V185','none','#fff894',7)),
  pin('wheel',3,'#5bddbd','#145b63',
    disc(128,112,65,ink,gold,9) +
    repeat(12,i=>group(`rotate(${i*30} 128 112)`,path('M128 51 V64','none','#7cd0cc',6))) +
    disc(98,93,18,'#f7a83b') + disc(158,93,18,'#f7a83b') +
    path('M82 130 Q82 86 128 86 Q174 86 174 130 C181 168 75 168 82 130Z','#ffbb4f') +
    path('M88 139 Q92 113 128 128 Q164 113 168 139 Q163 155 128 155 Q93 155 88 139Z','#fff8d2','none') +
    disc(108,117,5,ink) + disc(148,117,5,ink) +
    path('M121 129 Q128 124 135 129 L128 135Z M117 139 Q122 144 128 136 Q134 144 139 139','none',ink,3) +
    group('translate(126 68) scale(.71)',bolt)),
]

const metals = [
  ['#fff4c9','#feaf71','#aa512d','#ffdb9f','#a65131'],
  ['#ffffff','#d5edf5','#6d8cb5','#fafaff','#7596b8'],
  ['#fffad1','#ffdf72','#da7e15','#ffe992','#ee921a'],
]
function gradient(name, stops, axis='x1="0%" y1="0%" x2="28%" y2="100%"') {
  return `<linearGradient id="${name}" ${axis}>`+stops.map((color,i)=>
    `<stop offset="${i*100/(stops.length-1)}%" stop-color="${color}"/>`).join('')+'</linearGradient>'
}
function enamel({drawing,tier,bright,dark}) {
  const rim = metals[tier-1]
  const shape = 'M128 10 Q137 10 146 15 L212 48 Q224 54 224 68 V143 Q224 170 202 187 L147 229 Q128 244 109 229 L54 187 Q32 170 32 143 V68 Q32 54 44 48 L110 15 Q119 10 128 10Z'
  const scale = s => `translate(128 122) scale(${s}) translate(-128 -122)`
  const outline = (s, fill, stroke, w) => group(scale(s), path(shape,fill,stroke,w))
  return `<svg xmlns="http://www.w3.org/2000/svg" width="768" height="768" viewBox="0 0 256 256" stroke-linejoin="round" stroke-linecap="round">
    <defs>${gradient('rim',rim,'x1="12%" y1="5%" x2="74%" y2="100%"')}
      ${gradient('white',['#ffffff','#eaf8ff','#9abed5'])}
      ${gradient('gold',['#fffdd3','#ffe254','#ffae17'])}
      ${gradient('field',[bright,dark])}
      <clipPath id="fieldClip">${outline(.86,'#fff','none',0)}</clipPath>
    </defs>
    ${group('translate(0 6)',outline(1,ink,ink,7))}
    ${outline(1,'url(#rim)',ink,4)}
    ${outline(.967,'none',rim[0],2)}
    ${outline(.896,ink,rim[2],3)}
    ${outline(.86,'url(#field)',ink,1)}
    <g clip-path="url(#fieldClip)">
      <g opacity="0.105">${repeat(16,i=>group(`rotate(${i*22.5} 128 113)`, path('M128 113 L107 -18 H128Z','white','none')))}</g>
      <g opacity="0.14">${path('M0 128 L256 49 V0 H0Z','white','none')}</g>
    </g>
    ${outline(.835,'none',bright,1.5)}
    ${drawing}
    ${path('M66 184 Q128 190 190 184 L141 222 Q128 232 115 222Z',ink,'none')}
    ${repeat(tier,i=>star(128+(i-(tier-1)*.5)*24, tier===3 && i!==1 ? 196 : 201, tier===3 && i!==1 ? .74 : 1.04))}
    ${shine(49,51,.66)}
  </svg>`
}
await mkdir('art/awards',{recursive:true})
for (const pin of pins) {
  await sharp(Buffer.from(enamel(pin))).resize(224).png({palette:true, quality:97, effort:9}).toFile(`art/awards/${pin.id}.png`)
}
