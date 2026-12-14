// Build the leaf atlas from original plant geometry. No stock tree sprites.
// One tile is the fine growth on a single twig. The trunk, branches, branch
// angles, fold, illumination and movement come from the real-time renderer.
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { constants, zstdCompressSync } from 'node:zlib'
import { fileURLToPath } from 'node:url'
import { tmpdir } from 'node:os'
import sharp from 'sharp'

const folder = fileURLToPath(new URL('../art/botany/',import.meta.url))
await mkdir(folder,{recursive:true})
for (const [map, local, hash] of [
  ['diff','bark','b6d5dcde10b7cd1b36d70cd33a34724a'],
  ['nor_gl','bark-normal','8ae9907be7ce562c11aab619615d30d4'],
]) {
  const path = folder + local + '.jpg'
  const url = 'https://dl.polyhaven.org/file/ph-assets/Textures/jpg/1k/bark_brown_01/bark_brown_01_' + map + '_1k.jpg'
  const bytes = await readFile(path).catch(() => execFileSync('curl',['-fsSL','--retry','3',url],{maxBuffer:4<<20}))
  if (createHash('md5').update(bytes).digest('hex') !== hash) throw new Error('Unexpected source for ' + local)
  await writeFile(path,bytes)
}

let seed = 172559
const rand = () => (seed = (Math.imul(1664525,seed)+1013904223)>>>0)/2**32
const pick = (a,b) => a+(b-a)*rand()
const size=512, width=4*size
const clamp = v=>Math.min(255,Math.max(0,Math.round(v)))

// Use the photogrammetry's ambient occlusion in the interstices between
// chips and stones. Cache source files outside the runtime asset tree.
const scratch=process.env.KW_BOTANY_CACHE || tmpdir()+'/kw-botany'
await mkdir(scratch,{recursive:true})
for(const [key,name,diffuse,normal,occlusion] of [
  ['wood_chips','mulch','6e2f357759bf532e8e89dcb6441b2e3f','99d012a1645749512043f51e38a09162','98955d5df559b0511d9042c89522357c'],
  ['sandy_gravel','gravel','9808ac7c155cff11314a4fe200255c50','df94f818fdfab5afdaf11add554f51e7','bcba5a0759f5d98499d8ce4bceee8f59']
]) {
  const maps=[]
  for(const [id,suffix,hash] of [['Diffuse','diff',diffuse],['nor_gl','nor_gl',normal],['AO','ao',occlusion]]) {
    const path=scratch+'/'+key+'_'+id+'.jpg'
    const url='https://dl.polyhaven.org/file/ph-assets/Textures/jpg/1k/'+key+'/'+key+'_'+suffix+'_1k.jpg'
    const data=await readFile(path).catch(()=>execFileSync('curl',['-fsSL','--retry','3',url],{maxBuffer:4<<20}))
    if(createHash('md5').update(data).digest('hex')!==hash) throw Error('Invalid scan '+path)
    await writeFile(path,data)
    maps.push(await sharp(data).toColourspace('srgb').removeAlpha().raw().toBuffer())
  }
  const [colour,detail,ao]=maps
  for(let i=0;i<colour.length;i+=3) {
    const factor=0.53+0.47*ao[i]/255
    for(let j=i;j<i+3;j++) colour[j]=clamp(colour[j]*factor)
  }
  for(const [suffix,bytes] of [['',colour],['-normal',detail]]) {
    await sharp(bytes,{raw:{width:1024,height:1024,channels:3}})
      .jpeg({quality:91,chromaSubsampling:'4:4:4'}).toFile(folder+name+suffix+'.jpg')
  }
}
const rgb = (r,g,b)=>'rgb('+[r,g,b].map(clamp).join(',')+')'
const tint = (v,warm=0)=>rgb(v+warm*13,v,v-warm*18)
const xy = (x,y)=>[x,y]
const along = ([x,y],a,d,w=0)=>[x+d*Math.sin(a)+w*Math.cos(a),y-d*Math.cos(a)+w*Math.sin(a)]
const points = coords=>coords.map(p=>p.map(n=>n.toFixed(2)).join(',')).join(' ')
const split = (a,b,t)=>a.map((n,i)=>n+(b[i]-n)*t)
const twigOutline = [
  [0,0], [.23,-.13],[.27,-.06],[.46,-.12],[.42,.04],[.61,.07],[.38,.18],[.46,.22],
  [.26,.28],[.41,.41],[.36,.43],[.49,.73],[.29,.65],[.24,.79],[.12,.57],[.14,.77],[.077,.747],[0,1]
]
const oval = (birch, t)=>birch
  ? Math.pow(Math.sin(Math.PI*t**0.72),0.83)*.372*(1.-.23*t)
  : Math.pow(Math.sin(Math.PI*t),.83)*.281

function grow(species,variant,normal) {
  seed=1659 + 33961*variant + species*999
  let strokes=[], leaves=[], mark=0
  function wood(a,b,diameter) {
    const [x1,y1]=a,[x2,y2]=b
    const color=normal ? rgb(134,116,250) : rgb(125,99,72)
    strokes.push(`<path d="M${x1} ${y1} L${x2} ${y2}" fill="none" stroke="${color}" stroke-width="${diameter}" stroke-linecap="round"/>`)
  }
  function blade(p,angle,length,tone,slender=1) {
    const needle=species===2
    const axis = along(p,angle,length)
    const reach = Math.max(0, Math.min(1,...[axis[0],size-axis[0],axis[1],size-axis[1]].map(d=>d/24)))
    length *= .70 + reach * .30
    const bend=pick(-.115,.115), warm=pick(-.7,1), scale=pick(.6,1.09)*slender
    const lean=pick(-.43,.43), pitch=pick(-.42,.44)
    const pos=(s,t)=>along(p,angle,length*t,length*(bend*t*t+s*scale))
    const color=(s,shade)=>{
      const fold=0.26*s
      const x=Math.cos(angle)*(lean+fold)+Math.sin(angle)*pitch
      const y=Math.cos(angle)*pitch-Math.sin(angle)*(lean+fold)
      return normal ? rgb(128+96*x,128+96*y,255-43*(x*x+y*y)) : tint(tone*shade*(1+0.11*s-0.1*lean),warm)
    }
    if(needle) {
      const path=points([pos(-.059,0),pos(-.082,.45),pos(.01,1),pos(.084,.33),pos(.047,0)])
      leaves.push(`<polygon points="${path}" fill="${color(pick(-1,1),1)}"/>`)
      return
    }
    const half = species===0 ? twigOutline : Array.from({length:21},(_,i)=>{
      const t=i/20
      return [oval(species===1,t)*(i%2===1 ? 1 : species===1?.86:.975),t]
    })
    for(const s of [-1,1]) {
      const edge=half.map(([u,t],i)=>pos(s*u*pick(.93,1.08),t+(i>0&&i<half.length-1?pick(-.018,.018):0)))
      edge.push(pos(0,.65),pos(0,.36),pos(0,0))
      const id='g'+mark++
      const outline=points(edge)
      const ink=[color(s,.77),color(s,1),color(s,1.1)]
      leaves.push(`<linearGradient id="${id}" x2="35%" y2="100%"><stop stop-color="${ink[2]}"/><stop offset=".55" stop-color="${ink[1]}"/><stop offset="1" stop-color="${ink[0]}"/></linearGradient><polygon points="${outline}" fill="url(#${id})"/>`)
      const veins=species===0 ? [[.05,.42,.16],[.09,.34,.5],[.14,.33,.66],[.35,.13,.69]] :
        [.05,.21,.37,.53,.69].map(t=>[t,oval(species===1,t+.17)*.88,t+.2])
      for (const [t,u,v] of veins) {
        const l=points([pos(0,t),pos(s*u*.45,t+(v-t)*.61),pos(s*u,v)])
        leaves.push(`<polyline points="${l}" fill="none" stroke="${color(s,1.23)}" stroke-width="${length*.011}" opacity=".66"/>`)
      }
    }
    leaves.push(`<polyline points="${points([pos(0,-.06),pos(0,.37),pos(0,.65),pos(0,.98)])}" stroke="${color(-.1,1.22)}" stroke-width="${length*.016}" fill="none"/>`)
  }
  const lean=pick(-32,32), flare=pick(.82,1.08), fir=species===2
  const point=t=>xy(256+lean*t+Math.sin(t*6.4)*12*t,506-399*t)
  const shoots=fir ? 13 : [7,10,0,8][species]
  const branches=[]
  for(let j=0;j<shoots;j++){
    const t=j/shoots, start=point(t)
    wood(start,point((j+1)/shoots),7-4*t)
    if(j===0) continue
    for(const sign of [-1,1]) {
      const a=sign*(pick(.81,1.2)-t*.41)
      const len=(fir?200:147)*pick(.72,1.05)*flare*(.92+Math.sin(t*4)*.27-t*.29)
      const root=point(t+sign*.029)
      const kink=along(root,a,len*.54)
      const tip=along(kink,a*.78,len*.46)
      wood(root,kink,3.85-1.62*t)
      wood(kink,tip,2.61-1.26*t)
      branches.push({a,t,len,root,kink,tip})
    }
  }
  for(const {a,t,len,root,kink,tip} of branches) {
    const samples=fir ? 18 : species===1?3:2
    for(let i=0;i<samples;i++){
      const f=(i+.55)/samples
      const start=f<.5 ? split(root,kink,f*2) : split(kink,tip,2*f-1)
      const tone=pick(175,233)*(1-.19*(1-t))
      if (fir) {
        for(const sign of [-1,1]) {
          const angle=a*.78+sign*pick(.4,1.2)
          blade(start,angle,pick(19,43)*(1.16-.62*f),tone)
        }
      } else {
        const angle=a*.89+(i%2 ? 1:-1)*pick(.33,1.32)
        const l=pick(54,89)*(species===1?.84:1)
        const petiole=along(start,angle,.165*l)
        wood(start,petiole,1.5)
        blade(petiole,angle,l,tone)
      }
    }
    blade(tip,a*.77,pick(58,85)*(fir?.64:1),pick(198,244))
  }
  if (fir) {
    for(let k=0;k<54;k++) {
      for(const dir of [-1,1]) blade(point(.56+k/106),dir*pick(.18,.92),pick(20,52),pick(185,235))
    }
  } else blade(point(.99),-.126,pick(74,91),244)
  const svg=`<svg width="1024" height="1024" viewBox="0 0 512 512" xmlns="http://www.w3.org/2000/svg">${strokes.join('')}${leaves.join('')}</svg>`
  return Buffer.from(svg)
}

// KTX2 with a complete RGBA8 data-format descriptor, Zstd per mip. The
// alpha channel is linear for both formats. Store smallest levels first.
function ktx(levels, normal) {
  const dfd = 80+levels.length*24
  const header = Buffer.alloc(dfd+92)
  header.set([0xab,75,84,88,32,50,48,0xbb,13,10,26,10])
  ;[normal?37:43,1,width,width,0,0,1,levels.length,2,dfd,92].forEach((n,i)=>header.writeUInt32LE(n,12+4*i))
  header.writeUInt32LE(92,dfd)
  header.writeUInt16LE(2,dfd+8)
  header.writeUInt16LE(88,dfd+10)
  header.set([1,1,normal?1:2,0,0,0,0,0,4],dfd+12)
  for(let i=0;i<4;i++){
    const p = dfd+28+16*i
    header.set([8*i,0,7,i===3?(normal?15:31):i],p)
    header.writeUInt32LE(255,p+12)
  }
  const parts=[header]
  let offset=header.length
  for(let i=levels.length-1;i>=0;i--){
    const bytes=zstdCompressSync(levels[i],{params:{[constants.ZSTD_c_compressionLevel]:9}})
    header.writeUInt32LE(offset,80+24*i)
    header.writeUInt32LE(bytes.length,88+24*i)
    header.writeUInt32LE(levels[i].length,96+24*i)
    parts.push(bytes)
    offset+=bytes.length
  }
  return Buffer.concat(parts)
}

// We only average the pigment of covered pixels. Otherwise the black
// background leaks into a branch at a grazing angle or in a distant view.
function half(src,w) {
  const out = Buffer.alloc(w*w)
  for(let y=0;y<w;y+=2) for(let x=0;x<w;x+=2) {
    const a=4*(y*w+x), b=a+4, c=a+4*w, d=c+4
    const i=y*w+2*x
    const total=src[a+3]+src[b+3]+src[c+3]+src[d+3]
    if(total===0) continue
    out[i+3]=Math.round(total/4)
    for(let j=0;j<3;j++) out[i+j]=Math.round((src[a+j]*src[a+3]+src[b+j]*src[b+3]+src[c+j]*src[c+3]+src[d+j]*src[d+3])/total)
  }
  return out
}

// Maintain each species' projected leaf area at the material's 0.42
// alpha test. Without this, the spruce disappears in the overhead view.
function coverage(src,w,normal,target) {
  const out=Buffer.from(src)
  const tile=w/4
  for(let n=0;n<16;n++) {
    const origin = tile * (n%4+w*Math.floor(n/4)), hist=new Uint32Array(256)
    for(let y=0;y<tile;y++) for(let x=0;x<tile;x++) hist[src[4*(origin+y*w+x)+3]]++
    let scale=1
    if(w===width) target[n]=hist.slice(108).reduce((a,b)=>a+b,0)/(tile*tile)
    else {
      let covered=0, cutoff=255
      while(cutoff>0 && covered+hist[cutoff]<target[n]*tile*tile) covered+=hist[cutoff--]
      scale=108/Math.min(142,Math.max(62,cutoff))
    }
    for(let y=0;y<tile;y++) for(let x=0;x<tile;x++){
      const i=4*(origin+y*w+x)
      if(out[i+3]===0) {
        out[i]=out[i+1]=normal?128:189
        out[i+2]=normal?255:183
      }
      out[i+3]=normal ? 255 : clamp(out[i+3]*scale)
    }
  }
  return out
}

for(const normal of [false,true]) {
  const frames=[]
  for(let i=0;i<16;i++){
    // A texel gutter for trilinear and anisotropic filtering. The first
    // tile has a larger inset for the grass and ribbon swatch at (16,16).
    const pad=i===0 ? 72 : 16
    const input=await sharp(grow(Math.floor(i/4),i%4,normal)).resize(size-2*pad,size-2*pad).png().toBuffer()
    frames.push({input, left:i%4*size+pad,top:Math.floor(i/4)*size+pad})
  }
  const sheet=sharp({create:{width,height:width,channels:4,background:'#00000000'}})
  let src=await sheet.composite(frames).raw().toBuffer()
  // Reserve one pure texel through the coarsest level for solid geometry.
  for(let y=0;y<32;y++) for(let x=0;x<32;x++){
    const i=4*(y*width+x)
    src[i]=src[i+1]=normal?128:255
    src[i+2]=src[i+3]=255
  }
  // Palm leaflets, grasses and succulents have an uninterrupted midrib,
  // raised veins and irregular flecks. Texture U follows the leaf length.
  seed=132453
  for(let y=0;y<64;y++) for(let x=64;x<512;x++) {
    const i=4*(y*width+x),s=(y-32)/21,t=(x-76)/416
    const f=y+0.18*Math.cos(x*0.085+y*.7)+0.41*Math.sin(t*11+s)
    const stripe=0.38*Math.sin(f*0.99)+0.28*Math.cos(f*1.91)-0.36*Math.sin(f*0.47+1.23)
    const rib=Math.exp(-0.32*(32-f)**2)
    const grain=rand()-0.5
    const fade=Math.min(1,Math.abs(s))**6
    const pigment=224+stripe*23+rib*27+grain*12+11*t-fade*13
    src[i]=normal?clamp(128+grain*9):clamp(pigment+fade*21)
    src[i+1]=normal?clamp(128+35*stripe-rib*(f-32)*45):clamp(pigment)
    src[i+2]=normal?249:clamp(pigment-9-fade*17)
    src[i+3]=255
  }
  const name=normal?'leaves-normal':'leaves'
  if(process.env.KW_BOTANY_PREVIEW) {
    const dir=process.env.KW_BOTANY_PREVIEW
    await mkdir(dir,{recursive:true})
    await sharp(src,{raw:{width,height:width,channels:4}}).flatten({background:'#212835'}).resize(896).png().toFile(dir+'/'+name+'.png')
  }
  const levels=[], target=[]
  for(let w=width;w>=64;w/=2){
    levels.push(coverage(src,w,normal,target))
    src=half(src,w)
  }
  const bytes=ktx(levels,normal)
  await writeFile(folder+name+'.ktx2',bytes)
  console.log(name,bytes.length,'bytes, coverage',target.map(n=>Math.round(n*100)).join(' '))
}
