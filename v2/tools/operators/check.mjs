// Offline contract between studio.py's packed GLBs and live/operators.rs.
// Check the exported bytes as well as Blender's metadata, without a renderer.
import assert from 'node:assert/strict'
import {createHash} from 'node:crypto'
import {readFile} from 'node:fs/promises'

// This local asset keeps the Blender source rebuildable, including in
// the standalone model bundle. Rebuild it with extract_head.py.
const pilot = await readFile(new URL('../../../artwork/v2/ant-pilot.glb', import.meta.url))
assert.equal(createHash('sha256').update(pilot).digest('hex'),
  'f58607ddcdf5ca83ae1737b10e95126053f7e369b79c5d19b99369f9c4d959a6',
  'unexpected Ant head source')

function unpack(bytes) {
  assert.equal(bytes.toString('ascii', 0, 4), 'glTF', 'expected a GLB')
  assert.equal(bytes.readUInt32LE(4), 2, 'expected GLB 2')
  assert.equal(bytes.readUInt32LE(8), bytes.length, 'incorrect GLB length')
  let offset = 12
  function chunk(tag) {
    const size = bytes.readUInt32LE(offset)
    assert.equal(bytes.readUInt32LE(offset + 4), tag, 'incorrect GLB chunk type')
    const start = offset + 8
    offset = start + size
    assert(size % 4 === 0 && offset <= bytes.length, 'invalid GLB chunk length')
    return bytes.subarray(start, offset)
  }
  const gltf = JSON.parse(chunk(0x4e4f534a).toString('utf8')) // JSON
  const binary = chunk(0x004e4942) // BIN
  assert.equal(offset, bytes.length, 'unexpected trailing GLB data')
  assert.equal(gltf.asset.version, '2.0')
  assert.equal(gltf.buffers.length, 1)
  const buffer = gltf.buffers[0]
  assert(!buffer.uri && binary.length >= buffer.byteLength &&
    binary.length - buffer.byteLength < 4, 'expected one embedded buffer')
  return {gltf, binary}
}

// The exporter uses tightly packed floats, normalized colours and unsigned indices.
function array(gltf, binary, id, type) {
  const a = gltf.accessors[id]
  assert(a?.type === type && !a.sparse && Number.isInteger(a.count) && a.count > 0,
    `invalid ${type} accessor ${id}`)
  const view = gltf.bufferViews[a.bufferView]
  const Type = ({5121: Uint8Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array})[a.componentType]
  assert(Type && view?.buffer === 0, `unsupported format in accessor ${id}`)
  if (type === 'SCALAR') assert(Type !== Float32Array, 'expected unsigned indices')
  else if (type !== 'VEC4' || !a.normalized) assert.equal(Type, Float32Array)
  else assert.equal(Type, Uint16Array)
  const size = ({SCALAR:1, VEC2:2, VEC3:3, VEC4:4})[type] * Type.BYTES_PER_ELEMENT
  const start = view.byteOffset ?? 0
  const local = a.byteOffset ?? 0
  assert((view.byteStride ?? size) === size && start >= 0 && local >= 0 &&
    start + view.byteLength <= gltf.buffers[0].byteLength &&
    local + a.count * size <= view.byteLength, `bad range or stride in accessor ${id}`)
  return new Type(binary.buffer, binary.byteOffset + start + local, a.count * size / Type.BYTES_PER_ELEMENT)
}

// Ant's prop is built in Blender independently of the live Bevy head.
// Read the exported triangles in the cable's mating frame (latch up).
// Check that the centres are open, five sleeves have metal and DC+ is left.
function checkConnector(g, binary, parts, pivot) {
  const slots = [
    // x, height, bore radius in mm, populated
    [-13, 9, 5, false], [13, 9, 5, false],
    [-17, -9, 2.4, true], [17, -9, 2.4, true], [0, -15, 4.5, true],
    [-19, -64, 9, true], [19, -64, 9, true],
  ]
  // The two extra rays pass above the horizontal strokes of the + and −.
  const probes = [...slots, [-4, -62.5], [4, -62.5]]
  const first = probes.map(() => Infinity)
  const springs = new Set()
  const c = Math.cos(0.255), s = Math.sin(0.255)
  const cy = Math.cos(0.145), sy = Math.sin(0.145)
  for (const part of parts) {
    const positions = array(g, binary, part.attributes.POSITION, 'VEC3')
    const indices = array(g, binary, part.indices, 'SCALAR')
    const points = []
    for (let i = 0; i < positions.length; i += 3) {
      // Undo glTF's up-axis change, the GRIP pose and the nose offset in ant.py.
      const x = 1000 * (positions[i] + pivot[0])
      const y = 359 - 1000 * (positions[i + 2] + pivot[2])
      const z = 1000 * (positions[i + 1] + pivot[1]) - 968
      const a = c*x - s*y
      const u = s*x + c*y, v = cy*z - sy*a - 9, depth = 278 - cy*a - sy*z
      points.push([u, v, depth])
      if (Math.abs(depth - 9.5) < 0.01) {
        slots.forEach(([cx, height, radius], index) => {
          if (Math.abs(Math.hypot(u - cx, v - height) - 0.837 * radius) < 0.01) springs.add(index)
        })
      }
    }
    for (let i = 0; i < indices.length; i += 3) {
      const a = points[indices[i]], b = points[indices[i + 1]], d = points[indices[i + 2]]
      if (Math.min(a[2], b[2], d[2]) > 17) continue
      const bx = b[0] - a[0], by = b[1] - a[1], dx = d[0] - a[0], dy = d[1] - a[1]
      const det = bx*dy - by*dx
      if (Math.abs(det) < 1e-7) continue
      probes.forEach(([x,y], j) => {
        const t = ((x-a[0])*dy - (y-a[1])*dx) / det
        const r = (bx*(y-a[1]) - by*(x-a[0])) / det
        if (t >= 0 && r >= 0 && t+r <= 1) {
          first[j] = Math.min(first[j], a[2] + t*(b[2]-a[2]) + r*(d[2]-a[2]))
        }
      })
    }
  }
  slots.forEach(([x, y, , live], i) => {
    assert(Math.abs(first[i] - 16.8) < 0.02, `obstructed CCS1 bore at ${x}, ${y}, depth ${first[i]}`)
    assert.equal(springs.has(i), live, `incorrect CCS1 terminal at ${x}, ${y}`)
  })
  assert(first[7] < -0.2 && Math.abs(first[8]) < 0.01, 'CCS1 polarity mark reversed')
}

function check(model, bytes) {
  const {gltf: g, binary} = unpack(bytes)
  const parents = {Base: null, Chest: 'Base', ArmL: 'Chest', ArmR: 'Chest', Head: 'Chest'}
  if (model === 'ant') parents.Lids = 'Head'
  if (model === 'doc') parents.Tail = 'Base'
  if (model !== 'ant') parents.WristR = 'ArmR'
  if (model === 'mallard') parents.WristL = 'ArmL'
  const sole = [0,0]
  let darkest = 65535
  let lightest = 0
  const seen = new Set()
  const materials = new Set()
  let triangles = 0
  let floor = Infinity
  let top = -Infinity

  function joint(id, parent, origin) {
    const node = g.nodes[id]
    assert(node && !seen.has(node.name), `missing or repeated joint ${id}`)
    seen.add(node.name)
    assert.equal(parents[node.name], parent, `incorrect parent for ${node.name}`)
    const shift = node.translation ?? [0, 0, 0]
    assert(!node.matrix && !node.rotation && !node.scale && shift.length === 3 &&
      shift.every(Number.isFinite), `expected translation-only pivot for ${node.name}`)
    const pivot = origin.map((v, k) => v + shift[k])
    if (parent === null) assert.deepEqual(pivot, [0, 0, 0], 'Base must be at the origin')
    if (node.name === 'ArmL') assert(pivot[0] > 0, 'ArmL must be on screen right')
    if (node.name === 'ArmR') assert(pivot[0] < 0, 'ArmR must be on screen left')
    const parts = g.meshes[node.mesh]?.primitives
    assert(parts?.length, `empty joint ${node.name}`)
    if (model === 'ant' && node.name === 'ArmL') checkConnector(g, binary, parts, pivot)
    if (node.name === 'Lids') {
      assert.equal(parts.length, 2, 'missing lid or lash geometry')
      assert.deepEqual(g.meshes[node.mesh].extras?.targetNames, ['HalfBlink', 'Blink'])
      assert.deepEqual(g.meshes[node.mesh].weights, [0, 0], 'eyes should be open at rest')
    }
    for (const p of parts) {
      assert.equal(p.mode ?? 4, 4, 'expected triangles')
      assert(g.materials[p.material], `missing material on ${node.name}`)
      materials.add(p.material)
      const positions = array(g, binary, p.attributes.POSITION, 'VEC3')
      const normals = array(g, binary, p.attributes.NORMAL, 'VEC3')
      const indices = array(g, binary, p.indices, 'SCALAR')
      const tint = array(g, binary, p.attributes.COLOR_0, 'VEC4')
      const uv = array(g, binary, p.attributes.TEXCOORD_0, 'VEC2')
      const t = array(g, binary, p.attributes.TANGENT, 'VEC4')
      const count = positions.length / 3
      if (node.name === 'Lids') {
        assert.equal(p.targets?.length, 2, 'expected two lid poses')
        const travel = p.targets.map(target => {
          const delta = array(g, binary, target.POSITION, 'VEC3')
          const tilt = array(g, binary, target.NORMAL, 'VEC3')
          assert(delta.length === positions.length && tilt.length === normals.length)
          assert(delta.every(Number.isFinite) && tilt.every(Number.isFinite))
          let drop = 0
          for (let i = 1; i < delta.length; i += 3) drop = Math.max(drop, -delta[i])
          return drop
        })
        assert(travel[0] > .003 && travel[1] > .007 && travel[1] < .014 &&
          Math.abs(travel[1] - 2 * travel[0]) < .001, 'incorrect eyelid travel')
      }
      assert(uv.length === count * 2 && uv.every(Number.isFinite), 'bad UV set')
      assert(t instanceof Float32Array && t.length === count * 4, 'bad tangent format')
      assert(tint instanceof Uint16Array && tint.length === t.length, 'missing contact bake')
      for (let i = 0; i < t.length; i += 4) {
        const length = Math.hypot(t[i], t[i+1], t[i+2])
        assert(Math.abs(length - 1) < 0.001 && Math.abs(t[i+3]) === 1,
          `invalid tangent on ${node.name}`)
        assert(tint[i] === tint[i+1] && tint[i] === tint[i+2] && tint[i+3] === 65535,
          'non-neutral contact colour')
        darkest = Math.min(darkest,tint[i])
        lightest = Math.max(lightest,tint[i])
      }
      assert.equal(positions.length, normals.length, 'position and normal counts differ')
      assert(indices.length % 3 === 0 && indices.every(i => i < positions.length / 3),
        `invalid triangles on ${node.name}`)
      triangles += indices.length / 3
      assert(positions.every(Number.isFinite), `non-finite position on ${node.name}`)
      for (let i = 0; i < positions.length; i += 3) {
        const y = positions[i + 1] + pivot[1]
        if (node.name === 'Base' && Math.abs(y) < 0.002) sole[positions[i]+pivot[0] > 0 ? 1 : 0]++
        floor = Math.min(floor, y)
        top = Math.max(top, y)
        const length = Math.hypot(normals[i], normals[i + 1], normals[i + 2])
        assert(Math.abs(length - 1) < 0.001, `invalid normal on ${node.name}`)
      }
    }
    for (const child of node.children ?? []) joint(child, node.name, pivot)
  }

  const roots = g.scenes[g.scene].nodes
  assert.equal(roots.length, 1, 'expected one root')
  joint(roots[0], null, [0, 0, 0])
  assert.deepEqual(seen, new Set(Object.keys(parents)), 'unexpected joint hierarchy')
  assert.equal(seen.size, g.nodes.length, 'unreachable joints')
  assert(Math.abs(floor) < 0.005 && Math.abs(top - 1.80) < 0.02,
    `expected standing height 0 to 1.80 m, found ${floor} to ${top}`)
  assert.equal(materials.size, g.materials.length, 'unused materials')
  assert(sole.every(n => n > 8), 'each foot must touch the ground')
  assert(darkest > 0 && darkest < lightest && lightest >= 65000, 'missing occlusion range')
  assert(g.images?.length && g.images.length === g.textures?.length, 'expected shared textures')
  for (const image of g.images) {
    const v = g.bufferViews[image.bufferView]
    assert(!image.uri && v?.buffer === 0 && v.byteLength > 32, 'missing embedded texture')
    const offset = v.byteOffset ?? 0
    assert(offset >= 0 && offset + v.byteLength <= binary.length, 'invalid texture range')
    if (image.mimeType === 'image/png') {
      assert.equal(binary.readUInt32BE(offset), 0x89504e47, 'invalid PNG')
      const side = binary.readUInt32BE(offset+16)
      const portrait = model === 'ant' && image.name?.startsWith('Dispatcher-')
      assert.equal(side, portrait ? 2048 : 256, `unexpected texture dimensions for ${image.name}`)
      assert.equal(binary.readUInt32BE(offset+20), side)
    } else {
      assert.equal(image.mimeType, 'image/jpeg')
      assert.equal(binary.readUInt16BE(offset), 0xffd8, 'invalid JPEG')
    }
  }
  if (model === 'ant') {
    for (const name of ['Dispatcher-face', 'Dispatcher-detail', 'Dispatcher-roughness', 'Iris', 'Cornea', 'Tear film']) {
      assert(g.images.some(image => image.name === name), `missing pilot texture ${name}`)
    }
  }
  const sources = new Set()
  const unit = n => Number.isFinite(n) && n >= 0 && n <= 1
  for (const material of g.materials) {
    const pbr = material.pbrMetallicRoughness
    if (pbr?.baseColorTexture) {
      for (const attr of [pbr.baseColorTexture,pbr.metallicRoughnessTexture,material.normalTexture]) {
        const tex = g.textures[attr?.index]
        assert(g.images[tex?.source] && (attr.texCoord ?? 0) === 0, `missing map on ${material.name}`)
        sources.add(tex.source)
      }
    }
    // glTF omits the multiplicative factor for an untinted texture.
    const tint = pbr?.baseColorFactor ?? [1,1,1,1]
    assert(pbr && tint.length === 4 && tint.every(unit) &&
      unit(pbr.roughnessFactor ?? 1) && unit(pbr.metallicFactor ?? 1),
      `invalid PBR factors on ${material.name}`)
  }
  assert.equal(sources.size,g.images.length,'unreferenced images')
  console.log(`${model}.glb verified, ${seen.size} joints, ${triangles} triangles, ${materials.size} materials, ${sources.size} maps`)
}

for (const name of ['ant', 'mallard', 'doc']) {
  try {
    check(name, await readFile(new URL(`../../art/operators/${name}.glb`, import.meta.url)))
  } catch (error) {
    throw new Error(`${name}.glb failed validation`, {cause: error})
  }
}
