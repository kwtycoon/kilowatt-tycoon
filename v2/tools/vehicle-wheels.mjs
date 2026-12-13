// Original radial surface maps. Generated offline from the bundled Lato
// font and analytic profiles, projected in local hub space by vehicle.rs.
// Rebuild with node v2/tools/vehicle-wheels.mjs.
import {resolve} from 'node:path'
import sharp from 'sharp'

const art = resolve(import.meta.dirname, '../art')
const tau = 2 * Math.PI
const {abs, atan2, cos, exp, hypot, max, min, round, sin} = Math
const noise = (x,y) => {
  let u = Math.imul(x + 89129, 1059559) ^ Math.imul(y + 12401, 671613)
  u = Math.imul(u ^ (u >>> 17), 0x45d9f3b)
  return ((u ^ (u >>> 15)) & 1023)/1023 - .5
}
const line = (distance, width) => exp(-((distance/width) ** 2))
const disk = Buffer.alloc(1024 * 1024 * 3)
for (let y=0; y<1024; ++y) {
  for (let x=0; x<1024; ++x) {
    const u = x-511.5, v = y-511.5
    const r = hypot(u,v), a = atan2(v,u), grain = noise(x,y)
    let base
    if (r < 134) {
      // Polished edge and cast bevel on a dark hub medallion.
      const rim = 175*line(r-97,4) + 88*line(r-105,2)
      const n = 28+11*cos(a-.2)+grain*7+rim
      base = [n, n+6, n+9]
    } else if (r < 450) {
      const marks = 6*sin(r*.437) + 11*sin(r*1.787) + 7*sin(r*.173) + 14*noise(round(r),0)
      let n = 154 + 8*sin(a*3+r*.004) + marks + 24*grain
      n -= 58*line(r-209,43) + 52*line(r-437,8)
      for (const [i, target] of [309,374].entries()) {
        const t = (a+.035*i)*31/tau
        const dx = (t - round(t))*tau*target/31
        const d = hypot(dx,r-target)
        if (d<15) {
          n += 45*line(d-12,1.75)
          if(d<10) n = 24+2*(r-target)+6*grain
        }
      }
      base = [n+5,n+3,n]
    } else {
      // Curved shoulder sipes, scuffing and embossed border. Leave the
      // central tread on its original rolling UVs and original normal map.
      const t = a*56/tau + (r-466)*.004 + max(0,r-491)*.014
      const dx = (t-round(t))*tau*r/56
      const groove = line(dx,2.68)*min(1,max(0,(r-477)/17))
      const n = 30+(r-469)*.33 + 8*grain + 3*sin(a*7+r*.05)
        -groove*30 + 6*line(dx-4,1.7) + 12*line(r-477,1.51) - 12*line(r-474,1.38)
      base = [n+1,n+2,n+2]
    }
    for(let c=0;c<3;c++) disk[(y*1024+x)*3+c]=min(255,max(0,round(base[c])))
  }
}
const stamp = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256">
  <path fill="#0b1820" d="M148 61L66 141H124L99 201L185 110H133Z"/>
  <path fill="#dddeda" d="M148 54L66 134H124L99 194L185 103H133Z"/>
  <path fill="#99adc0" d="M66 134H124L99 194L136 121H78Z"/>
</svg>`)
await sharp(disk,{raw:{width:1024,height:1024,channels:3}})
  .composite([{left:384,top:384,input:stamp}]).removeAlpha()
  .png({palette:true,colors:180}).toFile(resolve(art,'vehicle-wheel.png'))

const lettering = []
for (const [label,center,w,h] of [
  ['N O R T H L I N E', 348,474,54],['E V', 715,117,51],
  ['T O U R I N G',1117,337,48],['R A D I A L',1561,312,38],
  ['TUBELESS',1884,168,30],
]) {
  const input = await sharp({text:{text:`<span foreground="#ffffff">${label}</span>`,
    fontfile:resolve(art,'Lato-Bold.ttf'),font:'Lato Bold 120',rgba:true}})
    .resize(w,h,{fit:'fill'}).png().toBuffer()
  lettering.push({input,left:center-w/2|0,top:(128-h)/2|0})
}
const raw = {width:2048,height:128,channels:3}
const type = await sharp({create:{...raw,background:'#000'}})
  .composite(lettering).greyscale().raw().toBuffer()
const wall = Buffer.alloc(2048 * 128 * 3)
for (let y=0;y<128;y++) {
  for (let x=0;x<2048;x++) {
    const i = y*2048+x
    const n = 26 + 9*noise(x,y) + 5*line(y-58,33)
      + 10*line(y-21,2) - 10*line(y-17,2) + 12*line(y-106,2) - 8*line(y-110,2)
      + line(y-11,6)*8*sin(x*tau/8) - 7*line(y-124,5)
      + (type[i]/255)*17 + ((type[i+4096]??0) - (type[i-4096]??0))*.116
      + 6*line(y-92,2)*max(sin(x*tau/64),0)
    for (let c=0;c<3;c++) wall[3*i+c]=max(0,round(n+c))
  }
}
await sharp(wall,{raw}).png({palette:true,colors:64}).toFile(resolve(art,'vehicle-sidewall.png'))
