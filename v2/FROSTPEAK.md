# Frostpeak Resort

At first chair, an SUV pulls in under the timber canopy while a snowmobile comes off the forest trail. Give each a place to charge before you open. Only the customers that stop at your station use your electricity. The other riders keep lapping the circuit.

## Play

In a regular company, open the station picker and rent **Frostpeak Resort** for $30,000. This adds a station to your existing save. A single 800 kVA utility connection serves six road bays and four pull-through lanes on packed snow. The two queues have separate entrances and exits.

- Put a transformer on the west utility pad. Install one charger by a paved bay and another by a blue-marked trail lane. The canopy roofs lift out of the way in Build and from above.
- A trail lane accepts Level 2 or CCS1. The Taiga Nomad carries 23 kWh and draws up to 6.6 kW on AC or 40 kW on DC. The Nomad Pro carries 24 kWh and peaks at 60 kW on DC, a little more than a 50 kW cabinet supplies. Cold weather can slow a charge further.
- Watch for a morning rush around 7–9 AM, top-ups at lunch and the last run around 3–5 PM. A reliable host can earn a recurring visit from Frostpeak Ski Patrol. The weekly **First chair** challenge starts with one road charger and one trail charger, with an expansion due on each of the next two days.

For a quick playtest with Mallard and ten paid-for chargers, use the preview. It starts at 8 AM. Press **Start day**, then **Follow** to watch a customer. The preview runs in a temporary company with saves disabled. Returning to the normal game restores access to your company.

| Start here | Native, from the repository root | Browser, on a running v2 build |
| --- | --- | --- |
| Equipped station | `cargo v2-dev --frostpeak` | `/?mute=1&frostpeak=1#play` |
| Whole 30-second rehearsal | `cargo v2-dev --frostpeak=film` | `/?mute=1&frostpeak=film#play` |
| From the first duck call | `cargo v2-dev --frostpeak=takeoff` | `/?mute=1&frostpeak=takeoff#play` |

The commands above start muted. For the browser’s higher detail setting add `&quality=full` before the hash. For the Québec French signs, hat patch and dialogue animation add `--lang=fr-CA` on desktop or `&lang=fr-CA` in the query.

## Rehearse The Off-Season

See the [bilingual script and shot timings](FROSTPEAK-SCRIPT.md). The short loop begins at second 19. The snow drops at 25 seconds. At 28.1 seconds Mallard takes the orange sled after his friends. He has 57 frames to get out of town.

Click or tap the picture to pause. **Resume** continues the shot, **Replay** restarts the loop and **Play Frostpeak** returns you to the lot. On a phone, hold the screen in landscape. To pause without showing the controls, use the keyboard.

| Key | During rehearsal |
| --- | --- |
| Space | Pause or resume |
| Left / Right | Pause and step one frame at 30 fps |
| Shift + Left / Right | Move one second |
| R | Restart the current loop |
| Esc | Return to play at the unopened station |

The performance uses the game’s storm effects, driver skeletons, connector contacts, sled and charge ports. Staged customers never book a charger or debit the company. The clean camera run has no interface or text overlays. Captions, stereo music, effects and the offer are added during export. The English and Québec French takes each have their own frame-by-frame bill motion. The interactive rehearsal shows the blocking silently. The exported studio cuts include the recorded performances.

## Record locally

Use a graphics-capable desktop with Rust, Node 22.12 or later, Python 3, FFmpeg and FFprobe. From the repository root, install the tools once.

```sh
npm ci --prefix v2
(cd v2 && npx playwright install chromium)
python3 -m venv target/frostpeak-audio
target/frostpeak-audio/bin/python -m pip install -r tools/audio/requirements.txt
```

The [studio recordings](../tools/audio/README.md#the-off-season) stay in a local cache. With the cached material available, capture one 4K performance for each language. The first export includes the 33-second musical ending. The next two commands use the same footage to make a 30-second spot and a smaller 1080p copy of the full cut.

```sh
export PYTHON="$PWD/target/frostpeak-audio/bin/python"
for language in en fr-CA
do
    sh v2/tools/record-frostpeak.sh --film --locale "$language" --studio --extended --uhd --samples 2
    take="v2/captures/frostpeak/frostpeak-film-$language-extended-4k-clean.mp4"
    node v2/tools/frostpeak-cut.mjs "$take" --studio --spot
    node v2/tools/frostpeak-cut.mjs "$take" --studio --hd
done
```

The [recorder](tools/record-frostpeak.sh) streams samples straight to FFmpeg. Each local export in `v2/captures/frostpeak/` has its own MP4 and SRT. The clean take has no overlays or audio. Run [the editor](tools/frostpeak-cut.mjs) on it to change the mix or titles without capturing again.

- The regular spot has 900 frames. With `--extended`, the singers enter as Mallard accelerates, then the announcer speaks over the village. The extra 90 frames bring the runtime to 33 seconds. `--spot` rebuilds the short mix and title treatment from that longer take.
- `--hd` downsamples a large take before drawing the captions. `--takeoff` starts an edit at the first duck call. To record only that sequence, omit `--film` from the recorder.
- Without the private audio cache, omit both `--studio` and `--extended` for the instrumental guide, or use `--clean` for the camera master alone. Recording and editing never spend credits.
- Run `node v2/tools/frostpeak-crest.mjs` to regenerate the two fictional outfitter patches from the shared artwork. Only the rehearsal requests a patch, and only in the selected language.

## Check and rebuild

- The [Tiled map](../assets/maps/07_frostpeak_resort.tmx) defines the legal routes and mounting positions. The [district](live/terrain/frostpeak.rs) adds the lodge, lift, mountains and circuit. The [sled model](live/traffic/special/sled.rs) is shared by the customers, racers and Mallard.
- Run `cargo v2-check -- frostpeak` for focused tests, then `sh v2/tools/verify-live.sh frostpeak frostpeak-film frostpeak-takeoff` to exercise paid visits and capture the key shots. Use `cargo v2-dev --verify-3d --verify-bays --resort-only` for one metered visit at each of the ten pads.
- With the Trunk build running, use `node --test v2/tests/frostpeak-3d.mjs` to check mouse and touch controls, replay, the return to the lot and a live charge. The tests use `http://127.0.0.1:8080/` by default. For another port run `FROSTPEAK_URL=http://127.0.0.1:4197/ node --test v2/tests/frostpeak-3d.mjs`.
- Run `node v2/tools/frostpeak-photo.mjs v2/captures/frostpeak/reveal.png` after the native film check to rebuild the station card. [Surface generators](art/neighborhood/README.md) cover snow, cedar, fir branches and the overhead sprites. The [audio tools](../tools/audio/README.md) cover both game speeds.
