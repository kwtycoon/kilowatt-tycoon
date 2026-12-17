// Bundle the small files needed by the 3D launch. Map dependencies in
// particular otherwise take hundreds of requests on a high-latency host.
// Byte offsets are relative to the payload following the JSON index.
import { createHash } from "node:crypto";
import { readFile, readdir, writeFile } from "node:fs/promises";
import { join } from "node:path";

const stage = process.env.TRUNK_STAGING_DIR;
// The radial menu and toast sprites can arrive after the first 3D draw.
// Keep the two packs independently cacheable and the raw files usable.
const station = process.argv[2] === "station";
const images = station
  ? /^(chargers|vfx)\/.*\.png$/
  : /^(world|fixed|ui\/(icons|catalog)|maps|tilesets|data|v2\/art\/icons)\/.*\.(png|tsx|tmx|json)$/;
const index = {};
const files = [];
let size = 0;
for (const dir of station ? ["assets"] : ["assets", "v2/art", "v2/live/locations"]) {
  const root = join(stage, dir);
  for (const name of (await readdir(root, { recursive: true })).sort()) {
    const path = name.replaceAll("\\", "/");
    if (path.startsWith("maps/spec/")) continue;
    const key = dir === "assets" ? path : dir + "/" + path;
    if (!images.test(key) &&
        !/^v2\/art\/(operators\/.*-portrait\.jpg|Lato-Bold\.ttf|charger\/unit-\d+\.png)$/.test(key) &&
        key !== "v2/art/lighting/albedo.jpg" && key !== "v2/art/neighborhood/lawn.png" &&
        key !== "v2/live/locations/first-street.jpg") continue;
    const file = await readFile(join(root, path));
    // Leave large optional 2D backdrops on the ordinary request path.
    if (file.length > 300000 && key.endsWith(".png")) continue;
    index[key] = [size, file.length];
    files.push(file);
    size += file.length;
  }
}
const header = Buffer.from(JSON.stringify(index));
const prefix = Buffer.alloc(4);
prefix.writeUInt32LE(header.length);
const bundle = Buffer.concat([prefix, header, ...files]);
const hash = createHash("sha256").update(bundle).digest("hex");
const name = `v2/${station ? "station" : "start"}-${hash.slice(0, 16)}.bin`;
await writeFile(join(stage, name), bundle);
console.log(name);
