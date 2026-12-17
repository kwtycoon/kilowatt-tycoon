# Editing the station audio

The game reads the [finished score](../../assets/sounds/README.md) and synthesizes its cues in [effects.rs](../../src/audio/effects.rs). Builds, tests and gameplay make no generation requests.

## Generating new takes

Run the following from the repository root with the [ElevenLabs CLI](https://elevenlabs.io/docs/eleven-agents/operate/cli) installed. The CLI uses its own login or an exported `ELEVENLABS_API_KEY`. Keep credentials out of the repository and the browser build.

```sh
python3 -m venv target/audio-venv
source target/audio-venv/bin/activate
python3 -m pip install -r tools/audio/requirements.txt
elevenlabs auth login
python3 tools/audio/score.py --generate marina
```

Only `--generate` spends credits. Choose one or more cue names from [score.py](score.py), or `all` for every missing music take. The shared [client](elevenlabs.py) calls the [music](https://elevenlabs.io/docs/api-reference/music/compose) and [sound effects](https://elevenlabs.io/docs/api-reference/text-to-sound-effects/convert) APIs. Results vary. Move an existing take out of `.local-audio/takes/` before requesting another version.

## Working from cached takes

```sh
python3 tools/audio/score.py all
python3 tools/audio/elevenlabs.py place payment fault repair alarm_theft
```

- Check the recorded beat grid. Set `MEASURED_BPM` if it differs from the prompt. In `EDITS`, choose the first bar and bar count. Leave at least 120 ms beyond the cut. [mix.py](mix.py) blends the pickup or wraps the ringing chord, then matches the music to −24 LUFS.
- Listen across the join, then copy approved loops from `.local-audio/score/` to `assets/sounds/score/`. Use 44.1 kHz stereo Vorbis. The native test checks decoded frame counts against each final Ogg granule. The browser sets the same loop endpoint even on decoders that include a padded block.
- The older `normal` and `fast` prompts in `elevenlabs.py` remain available for editing earlier releases. For effects, the script prints the loudest frequencies in 20 ms windows. Use those measurements to tune the resonators, attacks and decays in Rust.
- Keep raw API responses local. Review the [game audio terms](../../assets/sounds/README.md#reuse) when updating the score.

Run `cargo test --locked --features v2 --lib --bin kilowatt_tycoon -- audio:: handling::sound silent_launch launch_audio` to exercise playback decisions and decoding without opening an audio device.
