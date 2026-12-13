// Verify bundled vehicle art offline. --download restores the original assets
// from vinish.dev and only writes files matching the reviewed SHA-256 digests.
import {createHash} from 'node:crypto'
import {mkdir, readFile, writeFile} from 'node:fs/promises'

const files = {
  'electric-fastback': 'd7dae8863d0b6fc4fd42a6201b19f86cb67f3e3497fbe385d602396941939929',
  'hot-hatchback': 'fab901c9018e8c95d7157cb88427a458e865028d5547f00065310147cc5366ab',
  'luxury-suv': '40990c9f7c06e5407d8f52186ec2a393322e339acfaf88cd8a50e382daa5f8b8',
  'street-motorcycle': '7b36e3aab8a8cc908fad10ae58e3f6e23c5eaeed522a665953c1acfef3245631',
  'scooter': 'a52d8983c3ac2ad1a54ff88b762ff32e6b8a14cc95f78fc47b195090aab2675a',
  'sport-sedan': 'f17f4ab1b646743e5593266262b447744ea82aaf096d8a24863b1010bab6d7bf',
}

const directory = new URL('../art/vehicles/', import.meta.url)
const download = process.argv.includes('--download')
if (download) await mkdir(directory, {recursive:true})
for (const [model, digest] of Object.entries(files)) {
  const path = new URL(model + '.glb', directory)
  let bytes
  if (download) {
    const category = ['scooter','street-motorcycle'].includes(model) ? 'motorcycles' : 'realistic-cars'
    const res = await fetch('https://models.vinish.dev/' + category + '/' + model + '.glb')
    if (!res.ok) throw new Error(model + ' HTTP ' + res.status)
    bytes = Buffer.from(await res.arrayBuffer())
  } else {
    bytes = await readFile(path)
  }
  if (createHash('sha256').update(bytes).digest('hex') !== digest) {
    throw new Error(model + ' differs from the reviewed GLB. Check wheel pivots, socket placement, materials and licence before updating.')
  }
  if (download) await writeFile(path, bytes)
  console.log(model, 'verified')
}
