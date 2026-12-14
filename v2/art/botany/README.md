# Live vegetation and ground cover

[botany.mjs](../../tools/botany.mjs) uses a fixed seed to draw clusters of leaves and fronds, generate their tangent-space normals and build KTX2 texture levels that preserve coverage at a distance. The tree trunks and crowns are generated in 3D. [wind.wgsl](wind.wgsl) applies the same wind deformation to visible surfaces and their shadows.

Run `node v2/tools/botany.mjs` from the repository root after installing the v2 Node dependencies. The generator uses Node's Zstandard support. It checks source hashes and caches the scans used for mulch and gravel under `KW_BOTANY_CACHE` or the system temporary directory.

These three texture sets are available under [Poly Haven's CC0 license](https://polyhaven.com/license).

| Maps | Source |
| --- | --- |
| Bark color and normal | [Bark Brown 01](https://polyhaven.com/a/bark_brown_01) by Rob Tuytel |
| Mulch color, occlusion and normal | [Wood Chips](https://polyhaven.com/a/wood_chips) by eye-candy.xyz |
| Gravel color, occlusion and normal | [Sandy Gravel](https://polyhaven.com/a/sandy_gravel) by Charlotte Baglioni |

