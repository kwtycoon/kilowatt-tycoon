# Kilowatt Tycoon

Copyright © 2026 Relion Inc.

Jesse White developed the game at Relion Inc. with AI assistance. Relion Inc. licenses its original code, artwork and locally synthesized audio under the [GNU General Public License version 3 only](LICENSE) (`GPL-3.0-only`). This covers the game, workspace crates, tools and host.

Relion Inc. may separately license material it owns or has permission to relicense, including under proprietary terms. This notice grants no alternative license and leaves existing grants intact.

## Dependencies

Dependencies retain their own licenses. Both the game and host use `rustledger-core` 0.9.1 through `kwt-company`. Its [GPL-3.0-only license](LICENSE) is independent of Relion's grant. A proprietary distribution of the combined software would need [separate permission from Rustledger](https://github.com/rustledger/rustledger#license) or a replacement for that dependency.

## Game assets and data

These terms apply where the files are included. The standalone host contains no game art or recordings.

| Material | Terms and credits |
| --- | --- |
| 15 Eleven Music v2 recordings | Excluded from the GPL grant. See `assets/sounds/README.md` for the tracks and generation details, and the [ElevenLabs Music Terms](https://elevenlabs.io/music-terms) for usage rights. |
| Four cars and two motorcycles by [vinish.dev](https://vinish.dev/free-3d-models/) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). See `v2/art/vehicles/README.md` for sources and modifications. |
| [Grab3D](https://grab3d.com/license/) characters and [Poly Haven](https://polyhaven.com/license) textures and lighting | CC0. See the credits in `v2/art/people`, `v2/art/botany` and `v2/art/lighting`. |
| Lato and Unbounded fonts | SIL Open Font License 1.1. See `v2/art/OFL.txt` and `assets/ui/fonts/OFL.txt`. |
| Lucide and Feather icons | ISC and MIT notices in `v2/art/icons/LICENSE`. |
| kWwhat analytics SQL | MIT notice in `assets/analytics/kwwhat.sql`. |

## OCPI types

The game and host use types in `crates/kwt-ocpi/src/types.rs` adapted from [`ocpi` 0.3.5 by Niclas Rosengren](https://docs.rs/crate/ocpi/0.3.5/source/Cargo.toml.orig). The following MIT license applies to that upstream material.

```text
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
