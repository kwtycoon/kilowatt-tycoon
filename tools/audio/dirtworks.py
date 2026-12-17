"""Obtain a continuous, time-aligned performance. Nothing in game calls this.

Run with --generate to spend ElevenLabs credits on missing takes. The raw audio
and character boundaries stay in .local-audio/ across renders and mixes.
"""

import argparse
import base64
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "v2/live/dirtworks/film"
TAKES = ROOT / ".local-audio/dirtworks"
VOICES = {
    "en": ("Megan", "k56mKR2rds72oUAqTsob"),
    "fr-CA": ("Amélie", "UJCi4DDncuo0VJDSIegj"),
}


def dialogue(locale):
    filename = "dialogue.fr-CA.json" if locale == "fr-CA" else "dialogue.json"
    return json.loads((SCRIPT / filename).read_text(encoding="utf-8"))


def performance(locale):
    # Keep each sentence in context so the two halves of the joke share
    # an inflection. The pause after "even" is where the roof comes off.
    text = ""
    for i, (_, _, line, _) in enumerate(dialogue(locale)):
        if i:
            text += {1: " ", 3: "… ", 5: " "}.get(i, "\n\n")
        text += line
    return {
        "voice_id": VOICES[locale][1],
        "text": text,
        "language_code": locale[:2],
        "model_id": "eleven_v4" if locale == "en" else "eleven_multilingual_v2",
        "voice_settings": {"stability": 0.5} if locale == "en" else {"stability": 0.58, "similarity_boost": 0.79, "style": 0.08},
    }


def take(locale, generate):
    request = performance(locale)
    signature = hashlib.sha256(json.dumps(request, sort_keys=True).encode()).hexdigest()[:12]
    root = TAKES / f"{locale}-{signature}"
    path = root.with_suffix(".json")
    if not path.is_file():
        if not generate:
            raise SystemExit(f"Missing cached {locale} take, pass --generate to create it")
        print(f"Recording {locale} with {VOICES[locale][0]}, {len(request['text'])} characters", flush=True)
        args = ["elevenlabs", "text-to-speech", "convert_with_timestamps", "--retries", "0",
                "--output-format", "mp3_44100_128", "--format", "json"]
        for key, value in request.items():
            args.extend(["--" + key.replace("_", "-"), value if isinstance(value, str) else json.dumps(value)])
        result = subprocess.run(args, stdout=subprocess.PIPE)
        if result.returncode:
            error = json.loads(result.stdout or b"{}").get("error", {})
            raise SystemExit(str(error)[:720])
        path.write_bytes(result.stdout)
    payload = json.loads(path.read_bytes())
    alignment = payload["alignment"]
    if not alignment or not payload["audio_base64"]:
        raise ValueError(f"No dialogue or timestamps in {path}")
    root.with_suffix(".mp3").write_bytes(base64.b64decode(payload["audio_base64"], validate=True))
    print(f"{locale}: {root.name}, {alignment['character_end_times_seconds'][-1]:.3f}s", flush=True)
    return root, alignment


EFFECTS = {
    "tyres": (4.5, "Slow drive-by of enormous electric haul truck tires on rough dry quarry gravel. Heavy low rolling rumble, individual crisp pebbles crunch and scatter, soft high electric transmission whine as it recedes. No diesel or horn."),
    "crunch": (1.6, "A massive slow tire buckles a hollow rigid plastic cubicle. Sharp hollow wall crack then a deep plastic crumple and a loose plastic lid bouncing flat onto packed dirt."),
    "scrape": (2.8, "A heavy prefab cabin dragged across gravel, gritty low scraping with a long strained metallic creak and a wooden snap. Exterior, close."),
    "collapse": (3.4, "A sheet metal construction trailer folds in on itself under pressure. Low impact at once, steel creaking and tearing, roof crashing and light corrugated panels clattering to rest, dirt raining down. No explosion."),
    "plug": (0.85, "Close perspective mechanical foley of a heavy electric vehicle connector being seated. A short smooth sliding plastic sound, solid muted clunk, then one crisp spring-loaded latch click."),
    "wall": (1.05, "One large sheet of corrugated metal falls onto loose dirt, a blunt low thwack with a short tinny rattle, then silence."),
}


def effect(name, generate):
    duration, prompt = EFFECTS[name]
    path = TAKES / f"{name}.mp3"
    if path.exists():
        return
    if not generate:
        raise SystemExit(f"Missing {name} effect, pass --generate to create it")
    print(f"Recording {name}, {duration} seconds", flush=True)
    temp = path.with_suffix(".part.mp3")
    try:
        subprocess.run([
            "elevenlabs", "text-to-sound-effects", "convert", "--retries", "0",
            "--model-id", "eleven_text_to_sound_v3", "--output-format", "mp3_44100_128",
            "--duration-seconds", str(duration), "--text", prompt + " Dry isolated realistic location sound, no voice, no music.",
            "--output", str(temp),
        ], check=True)
        if temp.stat().st_size < 2048:
            raise ValueError(f"Short response for {name}")
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("locale", choices=[*VOICES, "foley"])
    parser.add_argument("--generate", action="store_true")
    args = parser.parse_args()
    TAKES.mkdir(parents=True, exist_ok=True)
    if args.locale == "foley":
        for name in EFFECTS:
            effect(name, args.generate)
    else:
        take(args.locale, args.generate)


if __name__ == "__main__":
    main()
