// Rebuild the Sites preview from the native --verify-marina pass.
import sharp from 'sharp'
import { resolve } from 'node:path'

await sharp(resolve(import.meta.dirname, '../captures/marina/berth-65.png'))
  .resize(696, 348, { fit: 'cover', position: 'centre' })
  .jpeg({ quality: 92 })
  .toFile(resolve(import.meta.dirname, '../live/locations/marina.jpg'))
