# Kilowatt Tycoon audio

The 19 stereo Vorbis loops in `score/` run for 18 minutes 46 seconds in total. Each station has a separate performance at 2×. Changing speed crossfades the two performances, keeping both playheads. Repairs bring in a quieter piece while the station pair waits.

| Station | 1× performance | 2× performance | Filename stem | Source |
| --- | --- | --- | --- | --- |
| First Street Station | Corner Pocket · 95 BPM | Saturday Rush · 116 BPM | `first-street` | Eleven Music v2 |
| QuickCharge Express | River Neon · 104 BPM | Express Lane · 124 BPM | `express` | Eleven Music v2 |
| Central Fleet Plaza | Desert Relay · 102 BPM | Shift Change · 126 BPM | `fleet` | Eleven Music v2 |
| Scooter Alley | Café Traffic · 112 BPM | Two-Step Alley · 134 BPM | `alley` | Eleven Music v2 |
| Breakwater Marina | Kingston Blue · 90 BPM | Full Wake · 112 BPM | `marina` | Eleven Music v2 |
| Dirtworks Depot | Bedrock · 98 BPM | Haul Road · 122 BPM | `dirtworks` | Eleven Music v2 |
| Frostpeak Resort | First Chair · 96 BPM | Powder Run · 128 BPM | `frostpeak` | Local synthesis |
| Canal Street | Canal Café · 96 BPM | Bridge Rush · 120 BPM | `canal-street` | Local synthesis |

Each stem has a `.ogg` and a `-fast.ogg` file. Three more Eleven Music v2 tracks play outside the station pairs. The browser and native loading screen use **First Light** (`ignition.ogg`, 100 BPM). Company setup uses **Open for Business** (`dispatch.ogg`, 104 BPM). Service uses **On the Bench** (`bench.ogg`, 88 BPM).

The game starts quiet on a new device. Tap **Sound off** while loading, use the speaker on the map or in the garage, or press **F9** to toggle all sound. In 3D, **Menu → Music** cycles between full volume, 40% and off while the master switch controls all game audio. The browser fetches music on demand.

## How the music was made

Jesse White generated the 15 Eleven Music v2 instrumentals on the Starter plan on December 17, 2026. [The score script](../../tools/audio/score.py) pairs a shared 4/4 prompt and rising four-note motif with a tempo, duration and instrumentation for each cue. [The ElevenLabs client](../../tools/audio/elevenlabs.py) requests a separate instrumental MP3 for each performance.

[The mixer](../../tools/audio/mix.py) cuts whole bars at the measured tempo, blends 120 ms across the loop boundary and targets −24 LUFS before exporting 44.1 kHz stereo Ogg Vorbis. For **Corner Pocket**, the prompt requested 96 BPM. The edit skips eight bars and keeps the next 24 at the recorded 95 BPM.

The [Frostpeak](../../tools/audio/frostpeak.py) and [Canal Street](../../tools/audio/canal.py) scripts synthesize the other four loops locally from note sequences and shared virtual instruments. They use no ElevenLabs recordings.

## Reuse

Relion Inc. licenses the four locally synthesized loops and the game's synthesized effects under [GPL-3.0-only](../../LICENSE).

**The 15 Eleven Music recordings are excluded from the GPL grant.** See the [ElevenLabs Music Terms](https://elevenlabs.io/music-terms), particularly Section 4 and Exhibit A. Before redistributing these recordings in a build, source archive or fork, verify that your use is covered or replace them with your own stereo Vorbis loops at the same paths.

The placement, payment, fault, repair and security cues are synthesized by the game. Five ElevenLabs Sound Effects v3 takes supplied timing and pitch references. The game contains no samples from those takes. Keep the raw references out of the repository and deployed assets. See [ElevenCreative Terms, Exhibit 4](https://elevenlabs.io/creative-terms).

The game works offline. Building and playing require no ElevenLabs account. See the [audio tools](../../tools/audio/README.md) for prompts and editing instructions.
