// Rebuild checked-in PBR resources using stock Node and the project's Sharp.
// Source assets and licenses are listed in art/lighting/README.md.
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { execFileSync } from 'node:child_process'
import { join } from 'node:path'
import sharp from 'sharp'

const cache = process.argv[2] || 'captures/lighting-sources'
await mkdir(cache, {recursive: true})
function source(filename, url) {
  const file = join(cache, filename)
  return readFile(file).catch(() => {
    execFileSync('curl', ['-fLsS', '--retry', '3', 'https://dl.polyhaven.org/file/ph-assets/' + url, '-o', file])
    return readFile(file)
  })
}

const pi = Math.PI
const clamp = x => Math.min(1, Math.max(0, x))
const smooth = t => t*t*(3-2*t)

// Decode the Radiance scanlines into a linear RGB panorama.
function panorama(file) {
  const header = file.subarray(0,1024).toString('ascii').match(/-Y (\d+) \+X (\d+)\n/)
  const [height,width] = header.slice(1).map(Number)
  const data = new Float32Array(width*height*3)
  let offset = header.index + header[0].length
  const row = new Uint8Array(4*width)
  for (let y=0; y<height; y++) {
    if (file.readUInt16BE(offset)!==514 || file.readUInt16BE(offset+2)!==width) throw Error('Unexpected HDR encoding')
    offset+=4
    for(let i=0;i<row.length;) {
      const n=file[offset++]
      if(!n) throw Error('Invalid HDR run')
      if(n>128) {
        row.fill(file[offset++],i,i+n-128)
        i+=n-128
      } else {
        row.set(file.subarray(offset,offset+n),i)
        offset+=n; i+=n
      }
    }
    for(let x=0;x<width;x++){
      const scale=2**(row[x+3*width]-136)
      for(let c=0;c<3;c++) data[(y*width+x)*3+c]=scale*row[x+c*width]
    }
  }
  // Keep bright street lamps without baking the camera exposure into the maps.
  const gain=0.19/(data.reduce((a,b)=>a+b,0)/data.length)
  for(let i=0;i<data.length;i++) data[i]=Math.min(36, data[i]*gain)
  return {data,width,height}
}

// Pack linear radiance in Vulkan E5B9G9R9. The KTX2 layout is mip-major,
// with the six faces contiguous in WebGPU order (+X,-X,+Y,-Y,+Z,-Z).
function rgb9e5(r,g,b) {
  const e=Math.max(-16, Math.ceil(Math.log2(Math.max(r,g,b)*512/511)))
  const s=2**(9-e)
  return Math.round(r*s)|(Math.round(g*s)<<9)|(Math.round(b*s)<<18)|((e+15)<<27)
}
function ktx(size, levels) {
  const dfd=80+levels.length*24
  // VK_FORMAT_E5B9G9R9_UFLOAT_PACK32 uses three 9-bit mantissas.
  // Each channel references the same 5-bit exponent. Write the complete
  // Khronos basic data format descriptor so strict readers can validate it.
  const descriptorSize=28+6*16
  const header=Buffer.alloc(dfd+descriptorSize)
  header.set([0xab,75,84,88,32,50,48,0xbb,13,10,26,10])
  ;[123,4,size,size,0,0,6,levels.length,0,dfd,descriptorSize].forEach((n,i)=>header.writeUInt32LE(n,12+4*i))
  header.writeUInt32LE(descriptorSize,dfd)
  header.writeUInt16LE(2,dfd+8)
  header.writeUInt16LE(descriptorSize-4,dfd+10)
  header.set([1,1,1,0,0,0,0,0,4],dfd+12)
  for(let channel=0;channel<3;channel++) {
    const start=dfd+28+channel*32
    header.set([channel*9,0,8,channel],start)
    header.writeUInt32LE(8448,start+12)
    header.set([27,0,4,channel|0x20],start+16)
    header.writeUInt32LE(15,start+24)
    header.writeUInt32LE(31,start+28)
  }
  let offset=header.length
  for(let i=levels.length-1;i>=0;i--) {
    const bytes=levels[i].length
    header.writeUInt32LE(offset,80+24*i)
    header.writeUInt32LE(bytes,88+24*i)
    header.writeUInt32LE(bytes,96+24*i)
    offset+=bytes
  }
  return Buffer.concat([header,...levels.reverse()])
}

// Hammersley samples from a cosine hemisphere or the GGX half-vector
// distribution. The view points along the normal for the split-sum IBL.
function kernel(count,roughness,diffuse) {
  const vectors=[]
  for(let i=0;i<count;i++){
    let u=0
    for(let n=i,w=.5;n;n>>=1,w*=.5) u+=w*(n&1)
    const phi=2*pi*i/count
    const z=diffuse ? Math.sqrt(1-u) : 2*(1-u)/(1+(roughness**4-1)*u)-1
    if(z<=0) continue
    const r=Math.sqrt(1-z*z)
    vectors.push([r*Math.cos(phi),r*Math.sin(phi),z,diffuse?1:z])
  }
  return vectors
}
function convolve({data,width,height},size,samples) {
  const pixels=new Uint32Array(6*size*size)
  let i=0
  for(let face=0;face<6;face++){
    for(let y=0;y<size;y++) for(let x=0;x<size;x++){
      const u=(2*x+1)/size-1, v=(2*y+1)/size-1
      const [a,b,c]=[[1,-v,-u],[-1,-v,u],[u,1,v],[u,-1,-v],[u,-v,1],[-u,-v,-1]][face]
      const len=Math.hypot(a,b,c)
      const nx=a/len, ny=b/len, nz=c/len
      const tx=c/Math.hypot(a,c), tz=-a/Math.hypot(a,c)
      let red=0,green=0,blue=0,sum=0
      for(const [sx,sy,sz,w] of samples){
        const dx=tx*sx+ny*tz*sy+nx*sz
        const dy=(nz*tx-nx*tz)*sy+ny*sz
        const dz=tz*sx-ny*tx*sy+nz*sz
        const ix=Math.floor(width*(.5+Math.atan2(dz,dx)/(2*pi)))%width
        const iy=Math.min(height-1,Math.floor(height*Math.acos(Math.max(-1,Math.min(1,dy)))/pi))
        const p=3*(iy*width+ix)
        red+=w*data[p]; green+=w*data[p+1]; blue+=w*data[p+2]; sum+=w
      }
      pixels[i++]=rgb9e5(red/sum,green/sum,blue/sum)
    }
  }
  return Buffer.from(pixels.buffer)
}
async function lighting(){
  const sky=panorama(await source('street.hdr','HDRIs/hdr/2k/modern_evening_street_2k.hdr'))
  const specular=[]
  for(let m=0;m<=8;m++){
    const samples=kernel(m===0?1:Math.min(512,16*2**m),m/8,false)
    specular.push(convolve(sky,256>>m,samples))
  }
  await writeFile('art/lighting/street-specular.ktx2',ktx(256,specular))
  await writeFile('art/lighting/street-diffuse.ktx2',ktx(32,[convolve(sky,32,kernel(1024,1,true))]))
}

// Seamless height variation at the scale of a 22 m lot. Wet aggregate
// darkens and the water film fills its valleys, flattening the normals.
function field(n){
  let seed=40213+n
  const grid=Float32Array.from({length:n*n},()=>{
    seed=(Math.imul(1664525,seed)+1013904223)>>>0
    return seed/4294967296-.5
  })
  return (u,v)=>{
    const x=Math.floor(u*n), y=Math.floor(v*n)
    const fx=smooth(u*n-x),fy=smooth(v*n-y)
    const at=(i,j)=>grid[(i%n)+(j%n)*n]
    return (1-fy)*(at(x,y)*(1-fx)+at(x+1,y)*fx)+fy*(at(x,y+1)*(1-fx)+at(x+1,y+1)*fx)
  }
}
async function asphalt(){
  const map=async name=>sharp(await source(name+'.jpg','Textures/jpg/2k/asphalt_01/asphalt_01_'+name+'_2k.jpg')).resize(512).removeAlpha().toColourspace('srgb').raw().toBuffer()
  const [diff,normal,height]=await Promise.all(['diff','nor_gl','disp'].map(map))
  const layers=[4,11,26,60,125,250].map(field)
  const size=2048
  const [albedo,normals,rm]=[0,1,2].map(()=>Buffer.alloc(size*size*3))
  for(let y=0;y<size;y++) for(let x=0;x<size;x++){
    const u=x/size, v=y/size, idx=(y*size+x)*3
    const sample=3*((x%512)+(y%512)*512)
    const elevation=layers.reduce((sum,noise,i)=>sum+noise(u,v)*.68**i,0)
    const pore=height[sample]/255-.5
    const wet=smooth(clamp(.46-elevation*2.45-1.5*pore))
    const raw=.77+.12*elevation-.21*wet
    const strength=.72-.66*wet
    for(let c=0;c<3;c++) albedo[idx+c]=Math.round(diff[sample+c]*raw*(1+c*.036))
    const dx=(normal[sample]-128)*strength+2*layers[3](u,v)
    const dy=(normal[sample+1]-128)*strength+2*layers[4](u,v)
    normals[idx]=128+dx; normals[idx+1]=128+dy
    normals[idx+2]=128+Math.sqrt(Math.max(0,127**2-dx*dx-dy*dy))
    rm[idx]=255
    rm[idx+1]=Math.round(255*clamp(.52-.37*wet+pore*.45))
    rm[idx+2]=Math.round(255*(.04+.12*wet))
  }
  for(const [name,pixels] of Object.entries({albedo,normals,rm})){
    await sharp(pixels,{raw:{width:size,height:size,channels:3}}).jpeg({quality:94,chromaSubsampling:'4:4:4'}).toFile('art/lighting/'+name+'.jpg')
  }
}
await lighting()
await asphalt()
