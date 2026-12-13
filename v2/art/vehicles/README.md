# Vehicle credits

The following original GLBs from the [Realistic Cars collection](https://vinish.dev/free-3d-models/realistic-cars) are by [vinish.dev](https://vinish.dev/free-3d-models/) under the [Creative Commons Attribution 4.0 International licence](https://creativecommons.org/licenses/by/4.0/).

- [Electric Fastback](https://models.vinish.dev/realistic-cars/electric-fastback.glb)
- [Hot Hatchback](https://models.vinish.dev/realistic-cars/hot-hatchback.glb)
- [Luxury SUV](https://models.vinish.dev/realistic-cars/luxury-suv.glb)
- [Sport Sedan](https://models.vinish.dev/realistic-cars/sport-sedan.glb)

The [Motorcycles collection](https://vinish.dev/free-3d-models/motorcycles) is also by [vinish.dev](https://vinish.dev/free-3d-models/) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

- [Street Motorcycle](https://models.vinish.dev/motorcycles/street-motorcycle.glb)
- [Scooter](https://models.vinish.dev/motorcycles/scooter.glb)

The source tree and full-quality builds use the original GLBs. The compact web build reduces texture sizes and removes unused texture maps and tangents while preserving the vehicle geometry. At runtime [vehicle.rs](../../bevy/vehicle.rs) reorients and scales each car and changes the paint, glass and lamp materials. The live version omits the mirrored fuel filler outlines and partitions the original driver’s door, window, mirror and interior trim into a separate moving assembly. [traffic.rs](../../live/traffic.rs) animates steering and wheel rotation using the model pivots.

[Bikes](../../live/traffic/bikes.rs) preserves the fork and swingarm transforms, rotates each side stand at its original hinge, fits lights and applies fleet paint for contracted deliveries. Rider anchors are measured on the imported seats, grips, pegs and floorboard. [Access](../../live/traffic/access.rs) locates the hinged charge covers and inlets on all six models.

The live EV conversions omit exhaust components. They add [car bumper trim](../../live/traffic/special/fascia.rs), [two-wheeler powertrains](../../live/traffic/special/powertrain.rs), revised floor pans, wheel surface finishes and fictional registration plates. The `.ao` sidecars store baked vertex shading derived from the six credited meshes, in source primitive order. Keep each sidecar with its corresponding GLB.

Run `node v2/tools/vehicles.mjs` from the repository root to verify the six local files offline. Use `node v2/tools/vehicles.mjs --download` to restore them from the original source. The script checks SHA-256 hashes before writing.

The game ships the derived files ready for use. To regenerate them locally, run these commands at the repository root with the v2 JavaScript dependencies installed and a Python environment containing `bpy` and `numpy`.

```sh
python v2/tools/vehicle-occlusion.py
node v2/tools/vehicle-trim.mjs
node v2/tools/vehicle-wheels.mjs
```
