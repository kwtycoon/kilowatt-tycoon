# Street scenes

The [street builder](../../live/terrain/streets.rs) places the surrounding roads, sidewalks and scenery relative to each TMX lot. The same meshes appear during play, in photo mode and in the [neighborhood views](../../live/neighborhood.rs). The renderer reuses the surroundings while the player changes equipment.

- [QuickCharge Express](../../live/terrain/streets/waterfront.rs) has a lowered river channel between two bridges, with [retail streets](../../live/terrain/streets/retail.rs) on the other side of the lot. [The river shader](river.wgsl) animates its surface normals using metres in world space.
- [Central Fleet Plaza](../../live/terrain/streets/industrial.rs) has an industrial yard with dry planting beds and granite. [The horizon](../../live/terrain/horizon.rs) uses different ridge profiles for each site.
- [Scooter Alley](../../live/terrain/streets/saigon.rs) uses Vietnamese storefront lettering. The [lettering mesh](letters.bin) comes from the bundled [Lato Bold typeface](../Lato-Bold.ttf) under the [SIL Open Font License](../OFL.txt).
- [Street trees](../../live/terrain/trees.rs) write depth alongside the other scenery. The [fragment shader](trees.wgsl) fades trunks and leaves together when the camera passes through a crown.

## Rebuild surfaces and lettering

From the repository root, install the Node dependencies with `npm ci --prefix v2`. For lettering, activate the [Blender Python environment](../operators/README.md#edit-and-export). The game uses the bundled outputs offline.

```sh
node v2/tools/neighborhood.mjs
node v2/tools/terrain.mjs
python v2/tools/storefront-type.py
```

The first script writes the brick and stone textures. The second generates lawn and decomposed granite. Each surface includes an albedo and a tangent-space normal map. The third script triangulates a small alphabet with Vietnamese accents. When adding signs, include the required precomposed characters in the alphabet.

Run `v2/tools/verify-live.sh sites` to check all twelve camera presets and save `v2/captures/campaign/district-*.png`. Use `v2/tools/record-neighborhoods.sh` to record the same views in motion.
