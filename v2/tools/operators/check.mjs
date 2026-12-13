// Offline contract between studio.py's packed GLBs and live/operators.rs.
// Check the exported bytes as well as Blender's metadata, without a renderer.
import assert from 'node:assert/strict'
import {readFile} from 'node:fs/promises'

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
  assert(a?.type === type && Number.isInteger(a.count) && a.count > 0,
    `invalid ${type} accessor ${id}`)
  if (a.sparse) {
    // Only the front of Antonia's shell moves. Blender encodes those
    // displacements as sorted overrides on an implicit all-zero array.
    const {indices, values, count} = a.sparse
    assert(type === 'VEC3' && a.componentType === 5126 && a.bufferView == null)
    assert(Number.isInteger(count) && count > 0 && count <= a.count)
    const keys = packed(gltf, binary, {...indices, count}, 'SCALAR', id)
    const offsets = packed(gltf, binary, {...values, count, componentType: 5126}, type, id)
    const data = new Float32Array(3*a.count)
    keys.forEach((key,i) => {
      assert(key < a.count && (!i || key > keys[i-1]), `bad sparse index on ${id}`)
      data.set(offsets.subarray(3*i, 3*i+3), 3*key)
    })
    return data
  }
  return packed(gltf, binary, a, type, id)
}

function packed(gltf, binary, a, type, id) {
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

// A valid box projection can still misplace the bill nail or put a dozen
// unrelated shafts across each vane. Test the authored landmarks in the GLB.
function checkDrake(g, binary, head, plumes) {
  // A far-away camera only draws Head. No part of the bill, neck ring
  // or skin may disappear with the high-detail feather layer.
  const base = new Set(head.map(p => g.materials[p.material].name))
  for (const name of ['Midnight blue crown', 'Bottle green plumage', 'Ivory neck ring',
    'Chestnut mantle', 'Ochre keratin', 'Warm lower mandible']) {
    assert(base.has(name), `missing permanent drake surface ${name}`)
  }
  const webCount = plumes.reduce((count, p) => count + g.accessors[p.indices].count / 3, 0)
  assert(webCount > 200000, 'missing close-up feather geometry')
  // Head and Plumes share a pivot. Check the actual silhouette across the
  // crown, since a dense layer of flat feathers can pass the triangle test.
  const crown = parts => parts.find(p => g.materials[p.material].name === 'Midnight blue crown')
  const cap = g.accessors[crown(head).attributes.POSITION].max[1]
  const feathers = crown(plumes)
  assert(feathers, 'missing close-up crown feathers')
  const tips = array(g, binary, feathers.attributes.POSITION, 'VEC3')
  const lifted = new Set()
  for (let i = 0; i < tips.length; i += 3) {
    if (tips[i+1] <= cap + 0.010) continue
    lifted.add(tips[i] < -0.03 ? 'left' : tips[i] > 0.03 ? 'right' : 'centre')
  }
  assert.equal(lifted.size, 3, 'expected raised feathers across both sides and centre of crown')
  for (const p of plumes) {
    const mat = g.materials[p.material]
    const tex = mat.pbrMetallicRoughness?.baseColorTexture
    const map = mat.name === 'Ivory neck ring' ? 'feathers-collar' : 'feathers-albedo'
    assert.equal(g.images[g.textures[tex?.index]?.source]?.name, map,
      'only feather surfaces may fade')
  }
  for (const name of ['Hazel', 'Corneal gloss', 'Corneal arc']) {
    assert(g.images.some(image => image.name === name), `missing drake eye texture ${name}`)
  }
  const lanes = new Set()
  const nail = new Set()
  for (const part of [...head, ...plumes]) {
    const material = g.materials[part.material]
    const tex = material.pbrMetallicRoughness?.baseColorTexture
    const map = g.images[g.textures[tex?.index]?.source]?.name
    if (map !== 'feathers-albedo' && map !== 'keratin-albedo') continue
    const uv = array(g, binary, part.attributes.TEXCOORD_0, 'VEC2')
    const xyz = array(g, binary, part.attributes.POSITION, 'VEC3')
    for (let j = 0; j < uv.length / 2; ++j) {
      const u = uv[2*j], v = 1 - uv[2*j+1]
      if (u <= 0 || v <= 0 || u >= 1 || v >= 1) continue
      if (map === 'feathers-albedo') {
        // Tip at the centre of an 8 × 16 mm cell, 1 mm from its end.
        if (Math.abs((u*8)%1 - .5) < .0001 && Math.abs((v*4)%1 - 15/16) < .0001) {
          lanes.add(Math.floor(u*8) + 8*Math.floor(v*4))
        }
      } else if (Math.abs(u*280 - 140) < 6 && v*280 > 258) {
        assert(xyz[3*j+2] > .315, 'bill nail should be at the leading edge')
        nail.add(material.name)
      }
    }
  }
  assert.equal(lanes.size, 32, 'missing drake feather atlas cells')
  for (const name of ['Ochre keratin', 'Warm lower mandible']) {
    assert(nail.has(name), `missing nail pigment on ${name}`)
  }
}

// The live work pose exchanges the takeaway cup for a handheld reader.
// Both props have to fit the same grip and detach without the glove.
function checkGrip(g, binary, parts) {
  const sides = new Set()
  let cup = false
  for (const part of parts) {
    const xyz = array(g, binary, part.attributes.POSITION, 'VEC3')
    const glove = g.materials[part.material].name === 'Espresso nappa'
    let removable = true
    for (let i = 0; i < xyz.length; i += 3) {
      const x = xyz[i] - .034, y = xyz[i+1] - .051, z = xyz[i+2] - .102
      if (xyz[i+2] <= .04) removable = false // host/motion/skin.rs
      if (Math.abs(y) < .041 && Math.abs(Math.hypot(x,z) - .038) < .003) {
        if (glove && Math.abs(x) > .020) sides.add(Math.sign(x))
        if (!glove) cup = true
      }
    }
    assert.equal(removable, !glove, 'cup exchange must leave the glove on the wrist')
  }
  assert(cup && sides.size === 2, 'reader requires a cup grip with opposing fingers')
}

// Metres from the work glove and armature in live/host/motion/release.rs.
const servicePivots = {
  Probe: [0,0,0],
  Base: [0,0,0], Thumb: [.036,.030,.043], Fingers: [.033,0,-.005],
  ArmL: [.235,1.312,0], ArmR: [-.235,1.312,0],
  ForearmL: [.289,1.049,.057], ForearmR: [-.289,1.029,.043],
}

// Absolute glTF coordinates in metres. Rehearsal rotates the feelers about
// the sockets, while the timer's sweep hand must stay centred on its rivet.
const antPivots = {
  Head: [0,1.428,.011], Jaw: [0,1.428,.011],
  AntennaL: [.062,1.659,.064], AntennaR: [-.062,1.659,.064],
  SecondHand: [0,1.19,.1726],
}

function checkSpeech(g, binary, mesh, pivot) {
  assert.deepEqual(mesh.extras?.targetNames, ['Speak', 'Round'])
  assert.deepEqual(mesh.weights, [0, 0], 'expected the resting smile')
  const moved = new Set()
  for (const part of mesh.primitives) {
    const mat = g.materials[part.material].name
    const xyz = array(g, binary, part.attributes.POSITION, 'VEC3')
    assert.equal(part.targets?.length, 2, `missing speech poses on ${mat}`)
    for (const [k,target] of part.targets.entries()) {
      const delta = array(g, binary, target.POSITION, 'VEC3')
      const tilt = array(g, binary, target.NORMAL, 'VEC3')
      assert(delta.length === xyz.length && tilt.length === xyz.length)
      assert(delta.every(Number.isFinite) && tilt.every(Number.isFinite))
      let drop = 0
      const tips = new Set()
      for (let i = 0; i < xyz.length; i += 3) {
        const side = Math.sign(xyz[i])
        if (xyz[i+1] + pivot[1] > 1.513) {
          assert(Math.hypot(delta[i],delta[i+1],delta[i+2]) < .000001, 'speech moved the eyes')
        }
        drop = Math.max(drop, -delta[i+1])
        if (mat === 'Copper tips' && (k ? -1 : 1)*side*delta[i] > (k ? .0019 : .008))
          tips.add(side)
      }
      assert(drop > .006 && drop < .0105, `unexpected jaw travel on ${mat}`)
      if (mat === 'Copper tips') assert.equal(tips.size, 2, 'both mandibles must articulate')
    }
    moved.add(mat)
  }
  for (const mat of ['Chestnut carapace', 'Mouth recess', 'Copper tips'])
    assert(moved.has(mat), `missing speech surface ${mat}`)
}

function check(model, bytes) {
  const {gltf: g, binary} = unpack(bytes)
  const service = model === 'service'
  const parents = service
    ? Object.fromEntries(Object.keys(servicePivots).map(k => [k, null]))
    : {Base: null, Chest: 'Base', ArmL: 'Chest', ArmR: 'Chest', Head: 'Chest'}
  if (model === 'ant' || model === 'mallard') parents.Lids = 'Head'
  if (model === 'ant') Object.assign(parents, {
    Jaw: 'Head', AntennaL: 'Head', AntennaR: 'Head', SecondHand: 'Chest',
  })
  if (model === 'doc') parents.Tail = 'Base'
  if (model !== 'ant' && !service) parents.WristR = 'ArmR'
  if (model === 'mallard') parents.WristL = 'ArmL'
  if (model === 'mallard') parents.Plumes = 'Head'
  const sole = [0,0]
  const probeFace = new Set()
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
    if (service) {
      assert(pivot.every((x,i) => Math.abs(x - servicePivots[node.name][i]) < .00001),
        `service pivot moved on ${node.name}`)
    } else if (parent === null) assert.deepEqual(pivot, [0, 0, 0], 'Base must be at the origin')
    if (node.name === 'ArmL') assert(pivot[0] > 0, 'ArmL must be on screen right')
    if (node.name === 'ArmR') assert(pivot[0] < 0, 'ArmR must be on screen left')
    const parts = g.meshes[node.mesh]?.primitives
    assert(parts?.length, `empty joint ${node.name}`)
    if (model === 'ant') {
      const expected = antPivots[node.name]
      if (expected) assert(pivot.every((x,i) => Math.abs(x-expected[i]) < .00001),
        `incorrect Ant pivot for ${node.name}`)
      if (node.name === 'ArmL') checkConnector(g, binary, parts, pivot)
      if (node.name === 'Jaw') checkSpeech(g, binary, g.meshes[node.mesh], pivot)
    }
    if (model === 'mallard' && node.name === 'Head') {
      const webs = g.nodes.find(n => n.name === 'Plumes')
      assert(webs && (!webs.translation || webs.translation.every(v => Math.abs(v) < 1e-6)),
        'feathers must share the head pivot')
      checkDrake(g, binary, parts, g.meshes[webs.mesh].primitives)
    }
    if (model === 'mallard' && node.name === 'WristR') checkGrip(g, binary, parts)
    if (node.name === 'Lids') {
      assert.equal(parts.length, 2, 'missing lid or margin geometry')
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
          const drop = [0, 0], rise = [0, 0]
          for (let i = 1; i < delta.length; i += 3) {
            const side = positions[i-1] + pivot[0] > 0 ? 1 : 0
            drop[side] = Math.max(drop[side], -delta[i])
            rise[side] = Math.max(rise[side], delta[i])
          }
          // The drake's lower lid meets its upper partner above centre.
          if (model === 'mallard') {
            for (const eye of [0, 1]) {
              assert(drop[eye] > .003 && rise[eye] > drop[eye] && rise[eye] < .017,
                `missing upper or lower sweep on eye ${eye}`)
            }
          } else for (const eye of [0, 1]) {
            assert(rise[eye] > .008 && rise[eye] < .019 && drop[eye] > 2*rise[eye],
              `incomplete compound eye closure on eye ${eye}`)
          }
          return Math.max(...drop)
        })
        const [min,max] = model === 'ant' ? [.042,.045] : [.007,.014]
        assert(travel[0] > .003 && travel[1] > min && travel[1] < max &&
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
        if (node.name === 'Probe') {
          const x = positions[i] + pivot[0], z = positions[i+2] + pivot[2]
          assert(z >= -.07601, 'tester geometry would penetrate the reader')
          if (Math.abs(z + .076) < .00001 && Math.abs(x) > .015 && Math.abs(y-.088) > .015)
            probeFace.add((x > 0 ? 2 : 0) + (y > .088 ? 1 : 0))
        }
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
  assert.equal(roots.length, service ? Object.keys(servicePivots).length : 1, 'incorrect root count')
  for (const root of roots) joint(root, null, [0, 0, 0])
  assert.deepEqual(seen, new Set(Object.keys(parents)), 'unexpected joint hierarchy')
  assert.equal(seen.size, g.nodes.length, 'unreachable joints')
  if (service) {
    assert.equal(probeFace.size, 4, 'all four corners of the tester must seat on the panel')
  } else {
    assert(Math.abs(floor) < 0.005 && Math.abs(top - 1.80) < 0.02,
      `expected standing height 0 to 1.80 m, found ${floor} to ${top}`)
    assert(sole.every(n => n > 8), 'each foot must touch the ground')
  }
  assert.equal(materials.size, g.materials.length, 'unused materials')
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
      const portrait = /^(?:keratin|feathers|Carapace)-/.test(image.name)
      const detail = /^(?:worsted|saddle|Toecap)-/.test(image.name)
      assert.equal(side, portrait ? 1024 : detail ? 512 : 256, `unexpected texture dimensions for ${image.name}`)
      assert.equal(binary.readUInt32BE(offset+20), side)
    } else {
      assert.equal(image.mimeType, 'image/jpeg')
      assert.equal(binary.readUInt16BE(offset), 0xffd8, 'invalid JPEG')
    }
  }
  if (model === 'ant') {
    for (const prefix of ['Carapace', 'Ommatidium', 'chitin', 'suede', 'Toecap']) {
      for (const map of ['albedo', 'roughness', 'normal']) {
        const name = `${prefix}-${map}`
        assert(g.images.some(image => image.name === name), `missing Ant texture ${name}`)
      }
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
  if (model === 'ant' || service) {
    // Repairs swap in separate arms. Texture indices are local to each GLB,
    // so compare the shared pigments by material name.
    const palette = new Map()
    for (const name of ['Vermilion crew jacket', 'Cream sleeve tape', 'Mahogany cuticle',
      'Graphite work gloves', 'Burnt orange suede']) {
      const surface = g.materials.find(m => m.name === name)
      assert(surface, `missing ${name} on ${model}`)
      palette.set(name, surface.pbrMetallicRoughness.baseColorFactor ?? [1,1,1,1])
    }
    return palette
  }
}

const palettes = {}
for (const name of ['ant', 'mallard', 'doc', 'service']) {
  try {
    palettes[name] = check(name, await readFile(new URL(`../../art/operators/${name}.glb`, import.meta.url)))
  } catch (error) {
    throw new Error(`${name}.glb failed validation`, {cause: error})
  }
}
assert.deepEqual(palettes.service, palettes.ant, 'repair arms differ from Antonia — rebuild both models')
