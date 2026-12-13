# Lighting and asphalt

The source assets come from [Poly Haven](https://polyhaven.com/). Both are CC0.

- [Modern Evening Street](https://polyhaven.com/a/modern_evening_street) by Grzegorz Wronkowski supplies the incident light for the station. The bake integrates the 2K HDR panorama into a diffuse irradiance cube and a roughness-filtered specular mip chain. Both store linear radiance in RGB9E5 KTX2.
- [Asphalt 01](https://polyhaven.com/a/asphalt_01) by Charlotte Baglioni and Dario Barresi supplies the color, height and OpenGL tangent-space normals. The bake uses height and a deterministic multiscale wetness field to vary the color, normals and surface response over a 22 m tile. The green channel of `rm.jpg` carries roughness, blue carries metallic response. Only the albedo uses sRGB.

To regenerate, run `npm ci` and `node tools/lighting.mjs` from `v2`. The script uses curl to cache the sources under `captures/lighting-sources`. The game loads the checked-in maps directly and needs no network access.

In the live game, [the asphalt shader](asphalt.wgsl) uses the baked roughness to locate depressions in the surface. [Paving](../../live/terrain/paving.rs) adjusts the water film and dust by site and weather. The [sky shader](sky.wgsl) draws haze, sunlight and cloud layers using the [solar rig](../../live/lighting.rs). [Mill River](../neighborhood/river.wgsl) shares the station lighting and screen-space reflections. These effects read the simulation clock and weather. Power generation and billing remain in the simulation.
