// Rebuild the Sites card from the native --verify-dirtworks pass.
import sharp from 'sharp'
import { resolve } from 'node:path'

const source = process.argv[2] ?? resolve(import.meta.dirname, '../captures/depot/shift.png')
await sharp(source)
  .resize(696, 348, { fit: 'cover', position: 'centre' })
  .jpeg({ quality: 92 })
  .toFile(resolve(import.meta.dirname, '../live/locations/dirtworks.jpg'))
