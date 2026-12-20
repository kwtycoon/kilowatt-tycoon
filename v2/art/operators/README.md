# Operator models

The character picker, pause menu and station use the same three articulated models. The shipped GLBs are self-contained. Blender is only needed to change them or render separate studio previews.

| Operator | Design | Source | Model |
| --- | --- | --- | --- |
| Antonia Watts | A fleet dispatcher in a red pit jacket, with a radio, stopwatch, reinforced gloves and lace-up work boots. | [Sculpt and grip](../../tools/operators/ant.py) · [Head](../../tools/operators/ant_head.py) · [Workwear](../../tools/operators/workwear.py) · [CCS1 plug](../../tools/operators/ccs.py) · [Classic portrait](../../../assets/characters/Main/Ant.png) | [ant.glb](ant.glb) |
| Mallard McCharge | A broad-shouldered drake in a worn pinstripe suit with leather elbow patches, gloves, a coffee, a case and welted lace-ups. | [Sculpt](../../tools/operators/mallard.py) · [Original portrait](../../../assets/characters/Main/Mallard.png) | [mallard.glb](mallard.glb) |
| Doc Volt Raccoon | A raccoon in a work coat, with a field meter, a thumb tucked in his pocket and treaded boots. | [Sculpt](../../tools/operators/doc.py) · [Original portrait](../../../assets/characters/Main/Raccoon.png) | [doc.glb](doc.glb) |

All three operators use locally generated Blender geometry and materials.

## Inspect in the game

Start with `cargo v2`. Choose an operator. The camera pulls back and the selected figure turns automatically. On the web, the portrait stays visible while the model loads. Scroll over the area you want to inspect. The model holds its angle until you zoom back out. Drag sideways to turn it or vertically to adjust the framing while zoomed. Right-click over the figure to reset the zoom. **Show portraits** returns all three to their opening views. The pause menu has the same drag and zoom controls on the selected operator.

During play, select your operator or press **O** with the selection tool active. The camera follows the operator on a walk and frames the cabinet when they start work. Press **F8** for a solo portrait. Use **C** to cycle through the face, hands, equipment, shoes and full figure. The third press frames Ant’s connector face. Scroll to zoom and drag with the middle mouse button to turn around the selected detail. Press **Esc** to leave the photo, then **O** or **Esc** to return to your previous camera.

During a **Connector stuck** call, click **Watch** to follow the work at the vehicle. The [service rig](../../live/host/motion/release.rs) moves the wrist, fingers and thumb of a shared [glove](service.glb) separately. Ant has two additional pairs of arm segments so she can put away the connector from her portrait and support the live plug.

## Check the bundled models

From the repository root, run these checks with Node.js 24 and a GPU-capable desktop.

```sh
node v2/tools/operators/check.mjs
v2/tools/verify-live.sh operators menus host mallard
KW_HERO=ant v2/tools/verify-live.sh hero
KW_HERO=mallard v2/tools/verify-live.sh hero
```

The [offline file check](../../tools/operators/check.mjs) reads the GLB buffers, triangle indices, normals, tangents, texture references, vertex shading, joint hierarchy, blinks, speech shapes and sole contacts. The native checks drive the picker with mouse events, capture the actual Bevy render targets in `v2/captures/details/`, zoom into the pause card and check the portraits under two lighting conditions at every site entrance. The in-world images are named `host-*.png`, `host-photo-*.png` and `host-alternate-*.png` in `v2/captures/`.

Run `v2/tools/record-route.sh mallard` to film the live materials at varying angles. The orbit uses the same **O** and **F8** camera as normal play. Look under `v2/captures/mallard/` for the seven inspection frames and `v2/captures/mallard.mp4` for the 13-second move.

## Antonia’s shell and workwear

The head uses a 1,024-pixel wraparound atlas with matching pigment, roughness and relief. Adjust the colour fields in `shell_finish` independently of the shell’s reflectance in [finishes.rs](../../live/operators/finishes.rs). The eyes have a separate iris map. Both eyelids take their UVs from the closed pose to limit stretching.

The orange suede pads share edges with the glove fingers. The cable hand follows the radius of the grip, while the other supports the plug body. The boot uppers share a mesh with their toe guards. Each half of the 512-pixel toecap atlas carries a different wear pattern.

## Feather and bill surfaces

[Drake](../../tools/operators/drake.py) generates two 1,024-pixel maps for each material channel. The sculpt assigns each feather to a vane in an eight-column, four-row sheet, using its own root, shaft and tip. Fine grooves in the colour, roughness and normal maps follow the direction of growth. The collar retains the vane detail with a neutral tint. [Plumage](plumage.wesl) shifts only the pigmented head feathers between blue and green with the angle of view. The shader runs with the portrait lights and the station's outdoor lighting.

The two halves of the bill share a 280 mm square surface, with distance measured along each curved section. The dark nail crosses the edge of the bill in one piece. The openings at the base are part of the mesh. The [male mallard in profile](https://commons.wikimedia.org/wiki/File:Mallard_(Anas_platyrhynchos)_male_head.jpg) and [Cornell's portrait](https://cdn.download.ams.birds.cornell.edu/api/v1/asset/80406401/640) were visual references. All texture fields and geometry for Mallard are generated locally.

The crown sits on a lower undercoat. Overlapping groups of swept feathers give it a broken outline while the base keeps its shape when the game hides individual feathers at a distance. The [browser build](../../tools/web-assets.mjs) preserves extra crown feathers to cover the join above the glasses. The [material setup](../../live/operators/finishes.rs) uses isotropic highlights on the web because directional highlights can leave black patches on the feathers and suit. Check both browser settings with **O**, **F8**, then **C** at First Street after dark.

After exporting Mallard, run `cargo v2-dev --verify-3d --verify-mallard` to check seven angles. Run `cargo v2-dev --verify-3d --verify-operators` and inspect `v2/captures/details/mallard-portrait.jpg`. Copy that portrait into `v2/art/operators/` so the web picker shows the same model while its meshes load.

## Edit and export

The checked-in models were built using Python 3.13, Blender’s `bpy` 5.3.1 and NumPy. Start each model in a fresh process from the repository root.

```sh
python3.13 -m venv "$HOME/.venvs/kw-operators"
. "$HOME/.venvs/kw-operators/bin/activate"
python -m pip install bpy==5.3.1 numpy==2.5.5
python v2/tools/operators/studio.py ant --draft --preview --close --yaw 16 --pitch 6
```

Run `python v2/tools/operators/service.py` to rebuild the shared glove, tester and sleeves in `service.glb`. Run `node v2/tools/operators/check.mjs` to check its eight pivots along with the three operator models. The tester attaches to the palm. Keep the centre of its rubber face aligned with `SENSOR` in [release.rs](../../live/host/motion/release.rs).

To rebuild Antonia after a change to either arm, run both `python v2/tools/operators/studio.py ant` and `python v2/tools/operators/service.py`. The model check compares the sleeve, cuticle and glove colours across both exports so they stay consistent during repairs. Copy the new `details/ant-portrait.jpg` from the native operator check into `v2/art/operators/` after inspecting the result.

Use `ant`, `mallard` or `doc`. **The default export replaces the named game GLB** after baking. Use `--out /tmp/variant.glb` to keep an experiment separate. The faster `--draft` skips the contact bake and procedural maps, and defaults to `/tmp/<name>.glb`. The release checks expect the full bake.

Add `--preview` to render a 900 × 900 Cycles image after export. The default image is `/tmp/kw-<name>.png`. Add `--preview-out` to choose another path or `--close` for a portrait. Yaw and pitch are in degrees, with yaw zero facing the character head-on.

```sh
for model in ant mallard doc
do
  python v2/tools/operators/studio.py "$model" || exit 1
done
node v2/tools/operators/check.mjs
```

## Assembly and motion

- Each module builds in metres, facing Blender −Y with +Z up. Soles start at Z = 0. The exporter converts to glTF +Y up and +Z forward.
- [Studio helpers](../../tools/operators/studio.py) evaluate modifiers and join geometry by joint, keeping one primitive per material on each joint. [Surface tools](../../tools/operators/surfaces.py) generate tileable colour, normal and metallic-roughness maps. Cycles bakes close contact shading into vertex colours within 6.8 cm. The game lights and shadows the whole figure, and [filters the maps](../../live/operators/finishes.rs) as the camera pulls back.
- Each `part(name, pivot)` uses an absolute pivot. The root `Base` holds both legs and the footwear. `Chest` pivots at the waist, with `Head`, `ArmL` and `ArmR` as children. Left means the operator’s left, on the viewer’s right.
- Ant and Mallard each have a `Lids` mesh under `Head`. Two glTF morph targets, `HalfBlink` and `Blink`, follow the curvature of each eye. Both weights default to zero. Each operator has an independent blink cycle.
- Antonia’s `Jaw` shares the `Head` pivot. It carries the continuous shell and mandibles. The `Speak` and `Round` targets move the lower face only. Drive the same two weights on every `AntMouth` primitive after `RestPose`. A neutral smile uses `[0, 0]`. Keep the sum at most one when blending.
- `AntennaL` and `AntennaR` pivot independently under `Head`. The radio side is +X. `SecondHand` pivots under `Chest` at the centre of the watch. Its fixed minute hand points to 14, the length of a 20-minute repair with the Efficiency Freak perk.
- The `Plumes` child shares the `Head` pivot. The individual vanes fade between 14 and 22 metres on desktop. WebGL2 culls them at 18 metres. The underlying coat, white collar, eyes, glasses and bill stay visible at every distance.
- Ant’s demonstration plug shares the contact layout of the live CCS1 lead. It has three upper sockets, two empty recesses, a pair of segmented DC contacts and a keyed seal. The offline check casts rays through all seven openings in the exported model, checks for springs only at the five active positions and verifies the raised DC+ mark on the left of the cable face. Wear belongs to the installed charging leads. Inspect those with **I** while following a customer or with a charger selected.
- Mallard’s `WristL` and `WristR` counter-rotate to keep the case and drink upright. Doc’s `WristR` moves the meter, and his `Tail` pivots from `Base`. Ant’s hands rotate with the connector about one common axis. The fingers are sculpted around each grip. [Studio gestures](../../live/operators.rs) use rigid joint transforms. [Station movement](../../live/host/motion.rs) adds leg and shoulder motion, foot placement and gestures for guard duty and repairs.
- If you reposition a foot, update the sole centres and shadow in [host.rs](../../live/host.rs), the geometry checks and the affected model export together.
