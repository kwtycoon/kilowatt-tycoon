// Rebuild the Sites and Continue card from the playable resort.
import sharp from 'sharp'
import { resolve } from 'node:path'

const source = process.argv[2] ?? resolve(import.meta.dirname, '../captures/frostpeak/valley.png')
await sharp(source)
  .resize(696, 348, { fit: 'cover', position: 'centre' })
  .jpeg({ quality: 92 })
  .toFile(resolve(import.meta.dirname, '../live/locations/frostpeak.jpg'))
