// Same leading-cell pivot as the 3D rigs. Rebuild with node v2/tools/quarry-sprites.mjs.
import sharp from 'sharp'
import { resolve } from 'node:path'
const yellow = '#efad20', edge = '#ffdc64', dark = '#292b2f', steel = '#818789'
const rect = (x,y,w,h,c,r=1) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${c}"/>`
const poly = (points,c) => `<polygon points="${points}" fill="${c}"/>`
const repeat = (n,f) => Array.from({length:n},(_,i)=>f(i)).join('')
const cab = (x,y,w,h) => rect(x,y,w,h,dark,3)+rect(x+2,y+1,w-4,h-2,'#6794a1',3)+rect(x+3,y+6,w-6,h-10,yellow,2)+rect(x+4,y+6,w-8,2,edge)+rect(x+5,y+h-10,w-10,5,steel)+rect(x+3,y+3,3,3,'#fff4cc')
const wheels = (x,y,h) => rect(x,y,11,h,dark,2)+repeat(Math.floor(h/4),i=>rect(x+1,y+2+i*4,9,2,'#555456'))
const rail = (x,y,w,h) => rect(x,y,w,h,'#ad5a12')+rect(x+1,y,w-2,h-2,yellow)+rect(x+1,y,1,h-1,edge)
const save = (path,w,h,art) => sharp(Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}">${art}</svg>`))
  .png().toFile(resolve(import.meta.dirname,'../../assets',path+'.png'))

const dirt = repeat(67,i=>`<ellipse cx="${13+i*37%34}" cy="${53+i*13%90}" rx="${2+i%6}" ry="${4+i%5}" fill="${['#8f4e31','#bf7646','#aa633c','#71432c'][i%4]}"/>`)
await save('vehicles/vehicle_haul_truck',60,158,
  rect(6,3,48,148,dark,5)+wheels(1,12,31)+wheels(48,12,31)+wheels(0,103,32)+wheels(49,103,32)+
  rect(4,6,52,138,yellow,3)+rect(7,2,46,5,steel)+cab(6,5,26,31)+rect(35,7,20,24,dark)+repeat(6,i=>rect(36,9+3*i,18,1,steel))+
  rail(1,27,58,14)+rect(6,43,48,110,'#643626',4)+dirt+rail(2,41,5,111)+rail(53,41,5,111)+rect(2,151,56,4,edge)+rect(8,155,44,2,steel))
await save('vehicles/vehicle_wheel_loader',55,135,
  rect(12,24,31,108,dark)+rect(17,13,21,70,steel)+repeat(2,i=>wheels(1+i*42,36,26)+wheels(1+i*42,89,26)+rail(14+i*20,18,7,43))+
  rect(9,69,37,64,yellow,4)+cab(11,64,33,32)+rect(16,100,23,23,dark)+repeat(5,i=>rect(17,102+4*i,21,2,steel))+
  rect(1,3,53,20,dark)+rail(1,16,53,7)+rect(0,1,55,4,steel)+repeat(7,i=>rect(2+i*8,0,3,6,'#bfc1b6')))
await save('vehicles/vehicle_excavator',55,144,
  rect(8,66,39,62,dark)+wheels(1,59,80)+wheels(43,59,80)+rect(7,77,41,66,yellow,6)+cab(6,75,19,33)+
  rect(12,112,31,21,dark)+repeat(5,i=>rect(14,114+4*i,27,2,steel))+rect(23,3,24,19,dark)+rect(23,2,24,5,steel)+
  rail(27,12,15,89)+rect(30,27,9,50,dark)+rect(33,32,3,41,'#ccced0')+rail(37,8,7,48)+rect(26,52,19,6,steel))
await save('vehicles/vehicle_bulldozer',60,126,
  rect(8,27,44,85,dark)+wheels(4,27,85)+wheels(45,27,85)+rail(14,28,32,78)+cab(15,65,30,35)+
  repeat(2,i=>rail(i*38+8,11,6,45)+rect(i*38+10,25,2,26,steel))+rect(18,32,24,25,dark)+repeat(6,i=>rect(19,34+i*4,22,2,steel))+
  rect(0,3,60,12,steel)+rail(0,10,60,6)+rect(0,1,60,4,'#b5bfbd')+rect(10,109,40,8,yellow)+repeat(3,i=>rect(i*16+12,111,5,14,steel)))
await save('world/tiles/tile_quarry_bay',64,64,rect(0,0,64,64,'#676360',0)+
  repeat(2,i=>rect(2+57*i,0,3,64,edge)+rect(10+40*i,0,4,64,'#565350'))+
  poly('21,24 32,10 43,24 37,24 37,29 27,29 27,24','#ece5cf')+
  poly('32,32 24,47 31,47 29,60 41,42 34,42 39,32',edge))
