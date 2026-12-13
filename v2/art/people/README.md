# Live character assets

Each GLB here derives from a rigged model published by Grab3D under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The source GLBs
identify Grab3D as the creator and Meshy as the automatic rigging tool.

| Source model | Game use |
| --- | --- |
| [Business Woman](https://grab3d.com/models/characters/business-woman/) | Customers and pedestrians. The full-detail source also supplies [Ant’s head and hair](../operators/README.md). |
| [Construction Worker](https://grab3d.com/models/characters/construction-worker/) | Technician |
| [Female Mechanic](https://grab3d.com/models/characters/female-mechanic/) | Technician |
| [Hiker](https://grab3d.com/models/characters/hiker/) | Cable theft |
| [Hoodie Teen](https://grab3d.com/models/characters/hoodie-teen/) | Hacker |
| [Man in T-shirt](https://grab3d.com/models/characters/man-in-t-shirt/) | Customers, pedestrians, riders and the brow detail on Construction Worker and Hoodie Teen |
| [Teacher](https://grab3d.com/models/characters/teacher/) | Customers and pedestrians |
| [Woman in Sweater](https://grab3d.com/models/characters/woman-in-sweater/) | Customers and pedestrians |

The compiler reduces each model from about 300,000 triangles to 44,000,
preserving the original UVs. It keeps
vertices at 8.5 mm intervals on the head and 5.5 mm on the hands for close-ups.
Each skeleton uses a translation-only bind pose in metres.
The original 24 body joints gain four finger joints for grasping. On customer
models, weights follow the web between the thumb and index finger on each
hand. The heels follow the ankle, with a smooth transition at the shoe collar.
Helmet shells, handheld devices and cable coils are original accessory geometry
in [tailor.rs](../../live/people/tailor.rs). The runtime joins each rigid
accessory into a single mesh.

## Surfaces and costumes

[The surface compiler](../../tools/people_surface.py) adjusts face and
hair silhouettes on four models. It transforms the smooth normals with
the local deformation and leaves the rig and UV seams in place. It
reprojects a small brow and nasal skin sample from Man in T-shirt onto
Construction Worker and Hoodie Teen. Both GLBs record the additional
source in `asset.extras.detailSource`.

The compiler projects surface positions and local occlusion into each UV
island, then refines eye and eyelid details, skin tones, directional hair
texture and clothing fibres. Occlusion, roughness and metalness occupy the
red, green and blue channels of a shared map. Bevy generates MikkTSpace
tangents on load. [The wardrobe](../../live/people/rig.rs) selects one
material per person, including alternate coloured fabrics, the teacher's
slate jacket and two riding outfits. The riding gloves, cuffs, reflective
trim and boots use the same skin and geometry as the on-foot customer.

## Walking and running

Every `.gait` sample stores 24 body-space joint transforms in skeleton order.
Each transform consists of seven little-endian 32-bit floats, an XYZ translation
in metres followed by an XYZW rotation quaternion. Finger motion is applied
separately at runtime.

- The technician, thief and hacker files contain 24 walk samples and 15 run
  samples. The game blends these into the corresponding service poses.
- The four customer files start with a little-endian 32-bit float giving the
  two-step distance in metres, followed by 25 walk samples. The compiler uses
  the moving shoe vertices to find the pavement contact patch, measures its
  travel through the loop, and corrects the body's motion relative to a
  constant-speed path. Keeping the last sample preserves the planted foot
  through the loop boundary. Sidewalk pedestrians advance by path distance
  in unscaled body metres. Customers use the same distance-based clips along
  the approach and return paths between the vehicle and the dispenser.
- Each customer clip ends with eight outsole samples per foot, left then
  right. A sample contains seven little-endian floats. The first two triples
  hold the weighted ankle and toe offsets of a retained mesh vertex. The last
  float stores its toe weight. The rig evaluates these after interpolation
  to keep a rolling heel or toe on the ground and position contact shadows.

## Handling a charge

[The visit plan](../../live/handling/plan.rs) samples the actual door, steps,
inlet, cover, holster and keyed plug on one timeline. [The pose solver](../../live/people/handling.rs)
uses each customer's bind lengths to position the knuckles around the grip,
support the barrel or reach for the flap. A rider can brace the free hand
on a knee at a low inlet. On turns the solver anchors each loaded foot to
the route at the middle of its own step. It evaluates each shoe separately
against the pavement, wheel stop and island. Waiting customers shift their
weight, adjust a sleeve or check a phone while the soles stay put. Returning
customers walk facing their direction of travel. An interrupted visit can
pivot in place and retrace a partial insertion.

## Rebuilding

Use an isolated Python environment with NumPy 2.3.4, Pillow 12.0.0, SciPy 1.16.3 and
meshoptimizer 0.2.30a0. From the repository root, run
`python v2/tools/people.py /tmp/kwtycoon-people`. The directory is a cache for
source GLBs, downloaded on first use and verified against the SHA-256 checksums
in the tool. The game loads the packaged GLBs locally.
