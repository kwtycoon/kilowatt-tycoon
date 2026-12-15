# Live character assets

Each GLB here derives from a rigged model published by Grab3D under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The source GLBs
identify Grab3D as the creator and Meshy as the automatic rigging tool.

| Source model | Game use |
| --- | --- |
| [Business Woman](https://grab3d.com/models/characters/business-woman/) | Driver and pedestrian. The full-detail source also supplies [Ant’s head and hair](../operators/README.md). |
| [Businessman](https://grab3d.com/models/characters/businessman/) | Commuter, driver and pedestrian |
| [Construction Worker](https://grab3d.com/models/characters/construction-worker/) | Technician |
| [Elderly Woman](https://grab3d.com/models/characters/elderly-woman/) | Retiree, driver and pedestrian |
| [Female Athlete](https://grab3d.com/models/characters/female-athlete/) | Runner, driver and pedestrian |
| [Female Mechanic](https://grab3d.com/models/characters/female-mechanic/) | Technician |
| [Female Pilot](https://grab3d.com/models/characters/female-pilot/) | Driver, rider and pedestrian |
| [Firefighter](https://grab3d.com/models/characters/firefighter/) | Fire engine driver |
| [Fisherman](https://grab3d.com/models/characters/fisherman/) | Marina driver, skipper and pedestrian |
| [Guitarist](https://grab3d.com/models/characters/guitarist/) | Pedestrian |
| [Hiker](https://grab3d.com/models/characters/hiker/) | Cable thief |
| [Hoodie Teen](https://grab3d.com/models/characters/hoodie-teen/) | Hacker |
| [Jungle Explorer](https://grab3d.com/models/characters/jungle-explorer/) | Visitor, skipper and cable thief |
| [Man in T-shirt](https://grab3d.com/models/characters/man-in-t-shirt/) | Driver, rider and pedestrian |
| [Mechanic](https://grab3d.com/models/characters/mechanic/) | Fleet driver, rider and pedestrian |
| [Nurse](https://grab3d.com/models/characters/nurse/) | Driver and pedestrian |
| [Teacher](https://grab3d.com/models/characters/teacher/) | Driver and pedestrian |
| [Teen Girl](https://grab3d.com/models/characters/teen-girl/) | Pedestrian, rider and hacker |
| [Woman](https://grab3d.com/models/characters/woman/) | Shopper, driver and pedestrian |
| [Woman in Sweater](https://grab3d.com/models/characters/woman-in-sweater/) | Driver and pedestrian |

## Casting and rendering

[The cast](../../live/people/cast.rs) has 21 customer looks across 13 people,
a dedicated fire engine driver and six riding outfits across four builds.
The visitor pool varies by site. The angler appears at the marina, and
fleet depots favour the mechanic. The selector considers who is already
in the scene before picking a face or repeating a jacket. A driver keeps
their appearance when stepping out, charging and getting back in.

Each GLB has one skinned mesh and a choice of materials. A character uses
one material at a time. The [compiler](../../tools/people.py) preserves UV
seams, surface detail, the face and the joints as it reduces the source.
The finished meshes have about 61,000 to 97,000 triangles each. The live
renderer shares meshes and textures between people and releases the CPU
copies after upload. Helmet shells, handheld devices and cable coils use
the game's [accessory geometry](../../live/people/tailor.rs).

[Surface processing](../../tools/people_surface.py) refines the face,
hair, clothing fibres, albedo and roughness. The brow and nasal details
on Construction Worker, Hoodie Teen and Firefighter include a skin sample
from Man in T-shirt. Nurse uses Woman in Sweater and Woman uses Female
Mechanic. Each adapted GLB records the additional source in
`asset.extras.detailSource`. Occlusion, roughness and metalness share the
red, green and blue channels of a single map.

## Hands and shoes

All 20 bodies use the same 58-joint layout. The 24 body joints are followed
by two grip guides per hand and 15 joints per hand. The thumb has a base,
hinge and pad. Each of the other fingers has three independently posed
links. Rest transforms are translations in metres.

[Hands](../../tools/people_hands.py) are fitted to each wrist, with continuous
skin weights across the cuff and thumb web. The surface includes rounded
pads, nail beds, creases and glove panels. [The pose solver](../../live/people/hands.rs)
curls each finger against the held object and opposes the thumb. A thumb
can swipe a phone, brace a cylinder or depress the release paddle.
[Surface tests](../../live/people/handling/tests/surface.rs) skin vertices
from the shipped GLBs and measure their distance to cases, cups, control
grips and connector parts.

[Footwear](../../tools/people_shoes.py) follows the individual upper and
sole. Lace-up shoes have fitted eyelets, crossing laces and knots. Pull-on
boots follow their own seams. Raised tread, welts, worn edges and separate
leather and rubber finishes share the body's rig and material. Heel and toe
weights drive both the rolling support point and the contact shadow.

## Motion data

A `.gait` file stores little-endian 32-bit floats. Each pose has 24 body-space
joint transforms in skeleton order. Each transform has XYZ translation
in metres followed by an XYZW rotation quaternion. The runtime solves
fingers separately.

| Field in file order | Contents |
| --- | --- |
| Stride | Distance travelled during a two-step walk |
| Walk | 25 poses, including the loop endpoint |
| Outsoles | Eight samples per shoe, left then right. Each stores a weighted XYZ ankle offset, a weighted XYZ toe offset and the toe weight. |
| Head | XYZ lip position relative to the head, then seated clearance above the hips, including headwear |
| Sprint, when present | Two-step distance and 15 poses for both technicians, both hackers and both thieves |

The compiler measures the travel of planted shoe vertices and corrects
the root for a constant-speed path. [The rig](../../live/people/rig.rs)
advances the clip by unscaled distance and checks the contact patches
after interpolation. [Cabin fitting](../../live/people/cabin.rs) uses seated
clearance and arm reach to keep hands on the turning rim and heels at
floor height.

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

## Rebuilding and reviewing

Run from the repository root. These versions were used with Python 3.14.
The cache holds the rigged source files. The compiler downloads missing
sources and checks each SHA-256 hash before use. A normal game uses the
packaged assets and never downloads the source models.

```sh
python3.14 -m venv /tmp/kwtycoon-people-env
/tmp/kwtycoon-people-env/bin/python -m pip install numpy==2.3.4 Pillow==12.0.0 scipy==1.16.3 meshoptimizer==0.2.30a0 scikit-image==0.26.0
/tmp/kwtycoon-people-env/bin/python v2/tools/people.py /tmp/kwtycoon-people
KW_MUTE=1 KW_NO_SAVE=1 v2/tools/verify-live.sh people cast
KW_MUTE=1 KW_NO_SAVE=1 v2/tools/record-route.sh people
```

The native checks write six sets of group, hand and shoe photos to
`v2/captures/people/`. The optional FFmpeg recording writes a silent,
1080p character reel to `v2/captures/people.mp4`.
