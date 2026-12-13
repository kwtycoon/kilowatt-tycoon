# Dirtworks Depot

Start at the repository root. Use `cargo v2-dev --dirtworks` for an equipped six-bay quarry with Antonia Watts. Press **Start day** to meet a haul truck, wheel loader, excavator and bulldozer. Watch the haul truck use the 1 MW MCS bay. The other machines can use the CCS1 bays. The utility connection, vehicle limits and power sharing determine what each session delivers.

This preview uses a temporary company. Renting Dirtworks from the normal site list gives your own company an empty property to build out.

## Rehearse the trailer

The [bilingual shooting script](DIRTWORKS-SCRIPT.md) covers the aerial, Ant and Pat’s exchange, the office and the MCS end card. The camera comes down past bay 03 in one shot. Ant turns to Pat at 6 seconds, the tyre reaches the toilet at 8.25 seconds and Pat answers at 9.3 seconds. In the review player, choose **Hey, Pat** or **Hé, Pat** to replay the exchange.

| Mode | Native | Browser with Trunk on port 8080 |
| --- | --- | --- |
| Play the opening | `cargo v2-dev --dirtworks` | [Open depot](http://127.0.0.1:8080/?dirtworks=1&mute=1#play) |
| English | `cargo v2-dev --dirtworks=film` | [Rehearse in English](http://127.0.0.1:8080/?dirtworks=film&mute=1#play) |
| Québec French | `cargo v2-dev --dirtworks=film --lang=fr-CA` | [Répéter en français](http://127.0.0.1:8080/?dirtworks=film&lang=fr-CA&mute=1#play) |

The scene loops for 30 seconds. Space pauses or resumes, R starts again, and the left and right arrows step one frame. Hold Shift with an arrow to jump a second. Esc takes you back to the equipped depot. The rehearsal stages the MCS dispenser one bay farther east so the camera can see the truck inlet, the office and Ant in one shot. The same connector, cable and handoff animation run in both modes.

The game supplies the clean picture and the lip movements for both speakers. For full-resolution assets on a capable desktop browser, add `&quality=full` before `#play`. Titles, dialogue, music and effects go into the finished video during the offline edit. Use the native capture for the final lighting and depth of field.

## Produce both cuts

Install FFmpeg with ffprobe, Node 22.12 or newer and the dependencies in `v2`. Use `(cd v2 && npm ci && npx playwright install chromium)` on a new machine. The end card uses the game logo, Unbounded and the system Impact face.

With the local audio takes in place, run the following from the repository root. The English and French recordings have different mouth animation and signage, so each needs its own clean render.

```sh
out="$PWD/v2/captures/dirtworks"
for lang in en fr-CA; do
  KW_FILM_LOCALE="$lang" KW_FILM_VOICE=elevenlabs \
    sh v2/tools/record-dirtworks.sh --uhd --samples 4 "$out/$lang" || break
done
node v2/tools/dirtworks-review.mjs "$out/en" "$out/fr-CA" "$out/master"
```

Open `master/index.html` locally to switch languages and resolutions at the same timecode. Choose **MCS · 1 MW** to inspect the closing shot. Use the arrows below the picture for individual frames. The folder contains both 4K and 1080p cuts with sound, clean plates for editing, SRT subtitles and the separate voice, effects and score tracks.

These settings sample four poses per frame over a 180° shutter. The edit stays at 30 fps and keeps each exposure inside its own shot. For a quick pass, omit `--uhd` and `--samples 4` and watch the 1080p output directly. Without `KW_FILM_VOICE`, the edit only uses procedural effects. Use `KW_FILM_VOICE=say` on macOS for a timing guide, or supply a 30-second WAV path.

To revise the offer or mix without reshooting, reuse the original language's clean plate. Set `KW_FILM_SCORE=0` to omit the music.

```sh
KW_FILM_UHD=1 KW_FILM_LOCALE=en KW_FILM_VOICE=elevenlabs \
  node v2/tools/dirtworks-cut.mjs "$out/en"
```

## Audio sources

The rendering and mixing commands work offline. The raw takes and alignments live in the ignored `.local-audio/dirtworks` folder. Check the local files with `python3 tools/audio/dirtworks.py en`, substituting `fr-CA`, `tag`, `foley` or `score` to check the other material.

Only add `--generate` when requesting a new ElevenLabs take. That option uses the signed-in ElevenLabs CLI and can spend credits. With FFmpeg and NumPy installed, `python3 tools/audio/dirtworks_edit.py --score` rebuilds the aligned voice files and the two dialogue JSON files used for lip movement and captions. The announcer cue in [dirtworks-tag.json](tools/dirtworks-tag.json) is separate so Ant stays silent during the closing offer.

The opening uses two separate pickups per language. Ant's original recording supplies every line from the walking shot onward. [dirtworks.py](../tools/audio/dirtworks.py) keeps the original lead-in for matching that cached take. The new lines live in `OPENING`. [dirtworks_edit.py](../tools/audio/dirtworks_edit.py) trims them to `INTRO` and writes a speaker name on Pat's cue. The timestamps and trims match these recordings. Listen again and adjust the trims if you replace a take. Run the editor before rebuilding the game so the dialogue and lip movements stay together.

## Verify a change

- `cargo v2-check dirtworks::film` checks motion, blocking and timing.
- `cargo v2-dev --verify-3d --verify-dirtworks-film` captures the story frames, checks both speakers and final connector contact, verifies the MCS rating and checks the company ledger.
- `cargo v2-dev --verify-3d --verify-dirtworks` exercises the depot with all four machines, including a real MCS energy transfer.

The shot boundaries live in [camera.rs](live/dirtworks/film/camera.rs). The office exit starts at frame 598 and the blade makes contact at frame 694. Frame 806 cuts to the MCS insert. Keep the cut and [closing graphic](tools/dirtworks-card.mjs) aligned when changing the edit.
