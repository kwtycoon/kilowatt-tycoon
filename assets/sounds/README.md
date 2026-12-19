# Kilowatt Tycoon audio

The original 15 instrumental recordings were made with Eleven Music v2 on the Starter plan on December 17, 2026. Frostpeak and Canal Street each add two locally synthesized performances. The 19 stereo Vorbis edits in `score/` run for 18 minutes 46 seconds in total. Each station has a separate performance at 2×. Changing speed crossfades the two performances, keeping both playheads. Repairs bring in a quieter piece while the station pair waits.

| Station | 1× performance | 2× performance | Filename stem |
| --- | --- | --- | --- |
| First Street Station | Corner Pocket · 95 BPM | Saturday Rush · 116 BPM | `first-street` |
| QuickCharge Express | River Neon · 104 BPM | Express Lane · 124 BPM | `express` |
| Central Fleet Plaza | Desert Relay · 102 BPM | Shift Change · 126 BPM | `fleet` |
| Scooter Alley | Café Traffic · 112 BPM | Two-Step Alley · 134 BPM | `alley` |
| Breakwater Marina | Kingston Blue · 90 BPM | Full Wake · 112 BPM | `marina` |
| Dirtworks Depot | Bedrock · 98 BPM | Haul Road · 122 BPM | `dirtworks` |
| Frostpeak Resort | First Chair · 96 BPM | Powder Run · 128 BPM | `frostpeak` |
| Canal Street | Canal Café · 96 BPM | Bridge Rush · 120 BPM | `canal-street` |

Each stem has a `.ogg` and a `-fast.ogg` file. The browser and native loading screen use **First Light** (`ignition.ogg`, 100 BPM). Company setup uses **Open for Business** (`dispatch.ogg`, 104 BPM). Service uses **On the Bench** (`bench.ogg`, 88 BPM).

The game starts quiet on a new device. Tap **Sound off** while loading, use the speaker on the map or in the garage, or press **F9** to toggle all sound. In 3D, **Menu → Music** cycles between full volume, 40% and off while the master switch controls all game audio. The browser fetches music on demand.

## Reuse

The 15 Eleven Music recordings accompany the game under the [ElevenLabs Music Terms](https://elevenlabs.io/music-terms), including the indie game provisions in Section 4 and Exhibit A. The project's GPL notice does not grant a separate license to the recordings. Before reusing them in another project, check the applicable rights or replace the files with your own stereo Vorbis loops at the same paths.

The placement, payment, fault, repair and security cues are synthesized by the game. Five ElevenLabs Sound Effects v3 takes supplied timing and pitch references. The game contains no samples from those takes. Keep the raw references out of the repository and deployed assets. See [ElevenCreative Terms, Exhibit 4](https://elevenlabs.io/creative-terms).

The game works offline. Building and playing require no ElevenLabs account. See the [audio tools](../../tools/audio/README.md) for prompts and editing instructions.
