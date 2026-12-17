"""Obtain time-aligned voice takes for Ant and Pat. Nothing in game calls this.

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


# Preserve the source take that contains Ant's delivery from 11 seconds on.
# The first four phrases identify that recording even after recutting the intro.
ORIGINAL_LEAD = {
    "en": ("The first thing you’ll notice about an electric fleet", "is how quiet it is.",
           "Your operators might not even", "notice the difference."),
    "fr-CA": ("La première chose qu’on remarque avec une flotte électrique,", "c’est le silence.",
              "Vos opérateurs pourraient même", "ne pas voir la différence."),
}

OPENING = {
    "en": ("Things are changing at Dirtworks.", "I used to have to YELL over that truck.",
           "Now it’s electric.", "Hey, Pat. Got a minute?", "I do now."),
    "fr-CA": ("Ça change, à Dirtworks.", "Avant, fallait que je CRIE pour me faire entendre.",
              "Là, le camion est électrique.", "Hé, Pat. T’as-tu une minute?", "Là, oui."),
}
PAT = {
    "en": ("Roger", "CwhRBWXzGAHq8TQ4Fs17"),
    "fr-CA": ("Félix", "RBhYSNMNu6b2CGZ9Fn1M"),
}


def dialogue(locale):
    filename = "dialogue.fr-CA.json" if locale == "fr-CA" else "dialogue.json"
    return json.loads((SCRIPT / filename).read_text(encoding="utf-8"))


def original(locale):
    return [[0, 0, line, []] for line in ORIGINAL_LEAD[locale]] + dialogue(locale)[-5:]


def pickup(locale, generate, *, pat=False):
    """Capture the changing projection in one take, then Pat's answer in isolation."""
    lead, truck, electric, question, reply = OPENING[locale]
    actor, voice_id = (PAT if pat else VOICES)[locale]
    if pat:
        prompt = f"[dry, matter-of-fact] {reply}"
    else:
        prompt = (f"[warm, conversational] {lead}\n{truck}\n"
                  f"[normal voice] {electric}\n[softly] {question}")
    if locale == "fr-CA":
        prompt = "[natural Québécois French accent] " + prompt
    request = {
        "voice_id": voice_id,
        "text": prompt,
        "language_code": locale[:2],
        "model_id": "eleven_v4",
        "voice_settings": {"stability": 0.5},
    }
    return aligned(("pat-" if pat else "intro-") + locale, actor, request, generate)


def performance(locale):
    # Keep each sentence in context so the two halves of the joke share
    # an inflection. The pause after "even" is where the roof comes off.
    text = ""
    for i, (_, _, line, _) in enumerate(original(locale)):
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
    return aligned(locale, VOICES[locale][0], performance(locale), generate)


def aligned(locale, actor, request, generate):
    signature = hashlib.sha256(json.dumps(request, sort_keys=True).encode()).hexdigest()[:12]
    root = TAKES / f"{locale}-{signature}"
    path = root.with_suffix(".json")
    if not path.is_file():
        if not generate:
            raise SystemExit(f"Missing cached {locale} take, pass --generate to create it")
        print(f"Recording {locale} with {actor}, {len(request['text'])} characters", flush=True)
        args = ["elevenlabs", "text-to-speech", "convert_with_timestamps", "--retries", "0",
                "--output-format", "mp3_44100_128", "--format", "json"]
        for key, value in request.items():
            args.extend(["--" + key.replace("_", "-"), value if isinstance(value, str) else json.dumps(value)])
        result = subprocess.run(args, stdout=subprocess.PIPE)
        if result.returncode:
            error = json.loads(result.stdout or b"{}").get("error", {})
            raise SystemExit(str(error)[:720])
        payload = json.loads(result.stdout)
        if not payload.get("alignment") or not payload.get("audio_base64"):
            raise ValueError(f"Incomplete {locale} take")
        path.write_bytes(result.stdout)
    payload = json.loads(path.read_bytes())
    alignment = payload["alignment"]
    if not alignment or not payload["audio_base64"]:
        raise ValueError(f"No dialogue or timestamps in {path}")
    root.with_suffix(".mp3").write_bytes(base64.b64decode(payload["audio_base64"], validate=True))
    print(f"{locale}: {root.name}, {alignment['character_end_times_seconds'][-1]:.3f}s", flush=True)
    return root, alignment


EFFECTS = {
    "keys": (2.4, "Close foley of one clerk typing a short email briskly on a real office keyboard. Irregular alternating keystrokes, two firm spacebar taps then a final return key. Clean individual keys."),
    "casters": (2.65, "Worn office chair rolling slowly across rough hard flooring. Plastic swivel caster wheels rattle over one floor seam, a faint squeak as a wheel swivels, then a short coast to a stop."),
    "forms": (2.35, "A stack of thin printer paper is knocked off a desk. A gust scatters individual pages, fluttering and flipping in the air. Detailed papery rustle, no impact or wind noise."),
    "gravel": (2.85, "Work boots take five measured steps on compacted gravel. Grit and stones crunch under each foot, distinct heel and toe sounds. Location recording outdoors."),
    "bucket": (1.45, "Heavy excavator bucket hooks under a steel beam with a clank, takes the strain with a short scraping groan. Heavy resonant metal, no motor."),
    "rivet": (1.45, "Two distinct rivets popping out of a stressed steel frame followed by a short sharp corrugated sheet metal buckle."),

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


def tag(locale, generate):
    """The off-camera announcer shared with Breakwater and Service Shift."""
    cues = json.loads((ROOT / "v2/tools/dirtworks-tag.json").read_text(encoding="utf-8"))
    line = cues[locale][2]
    note = ("[natural Québécois French accent] " if locale == "fr-CA" else "")
    spec = {
        "model_id": "eleven_v4", "language_code": locale[:2],
        "text": note + "[warm, brisk radio announcer] " + line,
    }
    path = TAKES / f"tag-{locale}.mp3"
    if path.exists():
        return
    if not generate:
        raise SystemExit(f"Missing {locale} announcer, pass --generate to record")
    temp = path.with_suffix(".part.mp3")
    try:
        subprocess.run([
            "elevenlabs", "text-to-speech", "convert", "--retries", "0",
            "--voice-id", "nPczCjzI2devNBz1zQrb", "--json", json.dumps(spec),
            "--output-format", "mp3_44100_128", "--output", str(temp),
        ], check=True)
        if temp.stat().st_size < 4096:
            raise ValueError(f"Incomplete {locale} announcer")
        temp.replace(path)
        print(f"Recorded {locale} tag with Brian, {len(spec['text'])} characters")
    finally:
        temp.unlink(missing_ok=True)


def score(generate):
    path = TAKES / "score.mp3"
    if path.is_file():
        return
    if not generate:
        raise SystemExit("Missing score, pass --generate to compose it")
    spec = {
        "model_id": "music_v2",
        "force_instrumental": True,
        "music_length_ms": 30000,
        "prompt": (
            "Original instrumental underscore for a 30-second beautifully shot industrial brand film. "
            "Clean, modern, understated, quietly self-assured and warm, no comedy. 96 BPM, D major, 4/4, "
            "twelve bars. Intimate felt electric piano, rounded electric bass played with fingers, restrained "
            "muted guitar harmonics and a precise low brushed drum groove. A short memorable rising three-note "
            "figure over spacious major ninth chords. Leave the midrange open for a speaking voice. "
            "First two bars almost silent, only a warm chord and a hint of pulse. From 5s to 22s ease into "
            "an unhurried syncopated pocket with a gentle sense of progress, no big builds. Thin out to "
            "keys and bass for the last three bars. End with a short settled chord with natural decay at 29s. "
            "Clean wide studio production. No vocals, no whistling, no sound effects, no bright lead or stingers."
        )
    }
    temp = path.with_suffix(".part.mp3")
    try:
        subprocess.run(["elevenlabs", "music", "compose", "--json", json.dumps(spec),
                        "--output-format", "mp3_44100_128", "--retries", "0",
                        "--output", str(temp)], check=True)
        if temp.stat().st_size < 320000:
            raise ValueError("Incomplete score")
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("locale", choices=[*VOICES, "foley", "score", "tag"])
    parser.add_argument("--generate", action="store_true")
    args = parser.parse_args()
    TAKES.mkdir(parents=True, exist_ok=True)
    if args.locale == "score":
        score(args.generate)
    elif args.locale == "tag":
        for locale in VOICES:
            tag(locale, args.generate)
    elif args.locale == "foley":
        for name in EFFECTS:
            effect(name, args.generate)
    else:
        take(args.locale, args.generate)
        pickup(args.locale, args.generate)
        pickup(args.locale, args.generate, pat=True)


if __name__ == "__main__":
    main()
