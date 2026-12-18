import { constants, zstdCompressSync } from 'node:zlib'

const clamp = v=>Math.min(255,Math.max(0,Math.round(v)))

// KTX2 with a complete RGBA8 data-format descriptor, Zstd per mip. The
// alpha channel is linear for both formats. Store smallest levels first.
function ktx(levels, normal, width) {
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
function coverage(src,w,normal,target,width,grid) {
  const out=Buffer.from(src)
  const tile=w/grid
  for(let n=0;n<grid*grid;n++) {
    const origin = tile * (n%grid+w*Math.floor(n/grid)), hist=new Uint32Array(256)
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

export function foliageAtlas(src, width, grid, normal = false) {
  const levels=[], target=[]
  for(let w=width;w>=grid*16;w/=2){
    levels.push(coverage(src,w,normal,target,width,grid))
    src=half(src,w)
  }
  return { bytes: ktx(levels,normal,width), target }
}
