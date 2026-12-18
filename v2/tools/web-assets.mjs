// Generate browser LODs in Trunk's staging area only. The checked-in GLBs
// remain the source of truth for native rendering, animations and tests.
import { NodeIO } from "@gltf-transform/core";
import { KHRMaterialsClearcoat, KHRMaterialsEmissiveStrength } from "@gltf-transform/extensions";
import { simplifyPrimitive } from "@gltf-transform/functions";
import { read as readKtx, write as writeKtx } from "ktx-parse";
import { MeshoptSimplifier } from "meshoptimizer";
import { readFile, readdir, realpath, writeFile } from "node:fs/promises";
import { join } from "node:path";
import sharp from "sharp";

const stage = process.env.TRUNK_STAGING_DIR;
if (!stage) throw Error("Run through Trunk");
const art = join(stage, "v2/art");
if (await realpath(art) === await realpath(join(import.meta.dirname, "../art"))) {
  throw Error("Refusing to transform the source models");
}
const io = new NodeIO().registerExtensions([KHRMaterialsClearcoat, KHRMaterialsEmissiveStrength]);
await MeshoptSimplifier.ready;

async function smallerTexture(bytes, limit) {
  const image = sharp(bytes);
  const { width, height, format } = await image.metadata();
  if (Math.max(width, height) <= limit) return bytes;
  image.resize(limit, limit, { fit: "inside" });
  return (format === "png" ? image.png() : image.jpeg({ quality: 85 })).toBuffer();
}

async function model(path, group) {
  const operator = group === "operators";
  const vehicle = group === "vehicles";
  const document = await io.read(path);
  const root = document.getRoot();
  // Keep every named pivot and material slot, including alternate clothing
  // colours referenced by the game but unused by the default glTF scene.
  // The compact web shader only samples pigment. Dropping the unused
  // maps also stops the loader computing tangents and linking an extra
  // shader for every combination of rig and surface.
  for (const material of root.listMaterials()) {
    material.setNormalTexture(null).setMetallicRoughnessTexture(null)
      .setOcclusionTexture(null).setEmissiveTexture(null);
  }
  for (const mesh of root.listMeshes()) {
    for (const prim of mesh.listPrimitives()) {
      const tangent = prim.getAttribute("TANGENT");
      prim.setAttribute("TANGENT", null);
      if (tangent?.listParents().length === 1) tangent.dispose();
    }
  }
  for (const texture of root.listTextures()) {
    if (texture.listParents().length === 1) texture.dispose();
    else texture.setImage(await smallerTexture(texture.getImage(), vehicle ? 64 : 128));
  }
  // Vehicles use baked per-vertex AO and face numbers for moving doors.
  // Only reduce their embedded maps. Keep every primitive and index.
  if (vehicle) return io.write(path, document);
  for (const mesh of root.listMeshes()) {
    for (const prim of mesh.listPrimitives()) {
      // Leave tiny details and blinking eyelid morph targets intact.
      if (prim.listTargets().length || (prim.getIndices()?.getCount() ?? 0) < 600) continue;
      simplifyPrimitive(prim, {
        simplifier: MeshoptSimplifier,
        ratio: operator ? 0.055 : 0.25,
        error: operator ? 0.009 : 0.004,
      });
    }
  }
  // Simplification can leave tiny disconnected submeshes empty. A missing
  // primitive changes the indices the operator animation system expects.
  for (const mesh of root.listMeshes()) {
    for (const prim of mesh.listPrimitives()) {
      if (prim.getIndices()?.getCount() === 0) throw Error("Empty mesh in " + path);
    }
  }
  await io.write(path, document);
}

// Reuse the tree atlas's coverage-correct mips. The 2048 and 1024
// levels alone would decompress to 20 MiB on the UI thread.
const leaves = join(art, "botany/leaves.ktx2");
const atlas = readKtx(await readFile(leaves));
while (atlas.pixelWidth > 512 && atlas.levels.length > 1) {
  atlas.levels.shift();
  atlas.pixelWidth >>= 1;
  atlas.pixelHeight >>= 1;
}
atlas.levelCount = atlas.levels.length;
await writeFile(leaves, writeKtx(atlas));

for (const group of ["operators", "people", "vehicles"]) {
  for (const name of await readdir(join(art, group))) {
    if (name.endsWith(".glb")) await model(join(art, group, name), group);
  }
}
for (const dir of ["lighting", "botany", "neighborhood", "addons", "upgrades"]) {
  for (const name of await readdir(join(art, dir))) {
    if (!/\.(png|jpg)$/.test(name)) continue;
    const file = join(art, dir, name);
    // Upgrade details span ~350 logical pixels. These banners load on demand.
    const limit = dir === "upgrades" ? 512 : 256;
    await writeFile(file, await smallerTexture(await readFile(file), limit));
  }
}
// Panel thumbnails and location previews are used at card size.
const locations = join(stage, "v2/live/locations");
for (const name of await readdir(locations)) {
  if (!name.endsWith(".jpg")) continue;
  const file = join(locations, name);
  await writeFile(file, await smallerTexture(await readFile(file), 448));
}
// Meter view fills the frame with tiny text and individual digits. Keep the
// original pixel grid. Indexed ink colours compress better than a half-size
// RGBA sheet and preserve the thin strokes of the contactless symbol.
const cabinet = join(art, "charger/atlas.png");
const lcd = await sharp(await readFile(cabinet))
  .png({ palette: true, dither: 0, compressionLevel: 9, effort: 4 })
  .toBuffer();
await writeFile(cabinet, lcd);
for (const name of await readdir(art)) {
  if (!/^vehicle-.*\.png$/.test(name)) continue;
  const file = join(art, name);
  await writeFile(file, await smallerTexture(await readFile(file), 512));
}
