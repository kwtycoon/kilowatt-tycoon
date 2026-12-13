// Repeatable surfaces for the buildable areas of each site, in metres.
import sharp from 'sharp'
import { fileURLToPath } from 'node:url'

const N = 512
const count = N*N
const image = new Uint8ClampedArray(count*3)
const elevation = new Float32Array(count)
const index = (x,y) => ((x+N)%N) + N*((y+N)%N)
let state = 2157
const rnd = () => (state = (Math.imul(state,1664525)+1013904223) >>> 0) / 4294967296
const field = Float32Array.from({length:count},()=>rnd()-.5)
function noise(x,y,n) {
  const u=x/n, v=y/n, a=Math.floor(u), b=Math.floor(v)
  const sample=(i,j)=>field[index(i%(N/n),j%(N/n))]
  const mix=(a,b,t)=>a+(b-a)*t
  return mix(mix(sample(a,b),sample(a+1,b),u-a),mix(sample(a,b+1),sample(a+1,b+1),u-a),v-b)
}
for (let y=0;y<N;y++) for(let x=0;x<N;x++) {
  const i = index(x,y)
  const dry = Math.max(0,noise(x,y,64)+noise(x,y,16)*.48)
  const broad = noise(x,y,128)
  const level = 27*broad+23*noise(x,y,16)+13*noise(x,y,4)
    + 5*Math.tanh(4*Math.sin(x/N*8*Math.PI + .2*noise(x,y,64)))
  image.set([69+level+dry*65,91+level+dry*35,46+.58*level+dry*24],3*i)
  elevation[i] = (rnd()-.5)*.24+.21*broad
}
for (let k=0;k<count*1.4;k++) {
  const x=Math.floor(rnd()*N), y=Math.floor(rnd()*N)
  const light = (rnd()-.55)*46 + (rnd()<.03 ? 41 : 0)
  const yaw = rnd()*2*Math.PI, length=2+Math.floor(rnd()*5)
  for (let j=0;j<length;j++) {
    const i=index(x+Math.round(Math.sin(yaw)*j),y+Math.round(Math.cos(yaw)*j))
    const delta = .66*(light+12*(j/length-.5))
    image[i*3]+=delta
    image[i*3+1]+=.85*delta
    image[i*3+2]+=.55*delta
    elevation[i]+=(j/length-.5)*.2
  }
}
const save = async (name, suffix) => sharp(image,{raw:{width:N,height:N,channels:3}}).png().toFile(fileURLToPath(new URL('../art/neighborhood/'+name+suffix+'.png',import.meta.url)))
async function maps(name) {
  await save(name, '')
  for(let y=0;y<N;y++) for(let x=0;x<N;x++) {
    const dx=elevation[index(x-1,y)]-elevation[index(x+1,y)]
    const dy=elevation[index(x,y+1)]-elevation[index(x,y-1)]
    const s=127/Math.hypot(dx,dy,1)
    image.set([128+dx*s,128+dy*s,128+s],3*index(x,y))
  }
  await save(name, '-normal')
}
await maps('lawn')

// Compacted decomposed granite. Each grain catches the light along its
// broken edge. The larger colour changes come from patches of fine dust.
for (let y=0;y<N;y++) for(let x=0;x<N;x++) {
  const i = index(x,y)
  const dust = noise(x,y,128)*.61+noise(x,y,64)*.29+noise(x,y,32)*.32
  const chip = noise(x,y,4)*.38 + noise(x,y,2)*.76 + (rnd()-.5)*.65
  const pigment = 18*dust + 54*chip + 9*noise(x,y,8)
  image.set([154+pigment+16*dust,130+pigment,106+pigment-10*dust],3*i)
  elevation[i] = .157*chip + .056*dust
}
for (let k=0;k<12600;k++) {
  const x=Math.floor(rnd()*N), y=Math.floor(rnd()*N)
  const r=.53+1.97*Math.pow(rnd(),3), a=rnd()*Math.PI
  const tone=[-42,-26,-19,-9,6,17,31][Math.floor(7*rnd())]
  const shade=[141+tone,124+tone,108+tone]
  for(let dy=-3;dy<=3;dy++) for(let dx=-3;dx<=3;dx++){
    const u=dx*Math.cos(a)-dy*Math.sin(a), v=dx*Math.sin(a)+dy*Math.cos(a)
    const d=Math.hypot(u,v*1.44)/r
    if(d>1.09) continue
    const i=index(x+dx,y+dy)
    elevation[i] += (.17+.028*r)*(1.-d)
    const slope = u*3.8+(rnd()-.5)*13.
    for(let c=0;c<3;c++) image[3*i+c] = shade[c]+slope
  }
}
await maps('granite')
