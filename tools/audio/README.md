# Editing the station audio

The game reads the [finished score](../../assets/sounds/README.md) and synthesizes its cues in [effects.rs](../../src/audio/effects.rs). Builds, tests and gameplay make no generation requests.

## Generating new takes

Run the following from the repository root with the [ElevenLabs CLI](https://elevenlabs.io/docs/eleven-agents/operate/cli) installed. The CLI uses its own login or an exported `ELEVENLABS_API_KEY`. Keep credentials out of the repository and the browser build.

```sh
python3 -m venv target/audio-venv
source target/audio-venv/bin/activate
python3 -m pip install -r tools/audio/requirements.txt
elevenlabs auth login
python3 tools/audio/elevenlabs.py --generate normal
```

Only `--generate` spends credits. Omit the name to generate all missing takes, or pass one or more of `normal`, `fast`, `place`, `payment`, `fault`, `repair`, `alarm_theft`. The [prompts](elevenlabs.py) call the [music](https://elevenlabs.io/docs/api-reference/music/compose) and [sound effects](https://elevenlabs.io/docs/api-reference/text-to-sound-effects/convert) APIs. Results vary. Move an existing take out of `.local-audio/takes/` before requesting another version.

## Working from cached takes

```sh
python3 tools/audio/elevenlabs.py normal fast
python3 tools/audio/elevenlabs.py place payment fault repair alarm_theft
```

- For music, check the tempo and adjust the first downbeat and bar count in [mix.py](mix.py) for each new performance. Leave at least 120 ms beyond the cut. Listen through the loop boundary, then copy the approved `.local-audio/normal.ogg` and `.local-audio/fast.ogg` to their respective paths in the score table.
- For effects, the script prints the loudest frequencies in 20 ms windows. Use those measurements to tune the resonators, attacks and decays in Rust. The game builds each cue on first use. Desktop playback and the 3D recorder share a 48 kHz PCM encoder. The browser copies the same station waveforms into Web Audio.
- Keep raw API responses local. Review the [game audio terms](../../assets/sounds/README.md#reuse) when updating the score.

Run `cargo test --locked --features v2 --lib --bin kilowatt_tycoon -- audio:: handling::sound silent_launch launch_audio` to exercise playback decisions and decoding without opening an audio device.
