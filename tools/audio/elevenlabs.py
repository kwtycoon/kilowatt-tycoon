"""Recreate the game audio references. Only --generate makes billable requests."""

import argparse
import json
import subprocess
from pathlib import Path

import soundfile as sf
from mix import music_loop, transients

LOCAL = Path(__file__).resolve().parents[2] / ".local-audio"
TAKES = LOCAL / "takes"

PALETTE = (
    "Original instrumental underscore for a cozy electric vehicle charging station "
    "management game. Sunny, curious, quietly industrious. D major, 4/4. "
    "Warm electric piano with jazzy major ninth chords, rounded muted bass, "
    "small wooden percussion and soft glassy synth plucks like blinking LEDs. "
    "A simple rising three-note motif reappears with space between phrases. "
    "Steady seamless groove from the first beat through the very last bar, "
    "constant level, no intro, breakdown, big fills, fade or final chord. "
    "Keep the upper register sparse for interface sounds. "
)
# Seconds, tempo, direction. Leave extra bars for the loop join.
MUSIC = {
    "normal": (
        66,
        96,
        (
            "Relaxed pocket, a gently swung shaker, brushed rim clicks and "
            "a spacious stereo pad. Let the piano answer the plucks."
        ),
    ),
    "fast": (
        54,
        120,
        (
            "Playful, buoyant electro funk with syncopated finger bass, "
            "a light four-on-the-floor kick, crisp hats and a mellow "
            "sixteenth-note synth arpeggio weaving around the keys."
        ),
    ),
}

EFFECTS = {
    "place": (
        0.65,
        (
            "A heavy EV charging pedestal locks into its base. One satisfying "
            "low cushioned clunk followed immediately by a precise steel latch tick."
        ),
    ),
    "payment": (
        0.65,
        (
            "Subtle electronic payment accepted. Two quick delicate rising "
            "glass mallet pings, like a coin catching the light, soft short decay."
        ),
    ),
    "fault": (
        0.85,
        (
            "Equipment fault notification from a small digital panel. Two short "
            "descending slightly buzzy muted synth blips. Restrained and clear."
        ),
    ),
    "repair": (
        1.1,
        (
            "Power restored. A firm electrical relay snaps closed, then three "
            "soft bell-like synth tones rise in a bright major triad."
        ),
    ),
    "alarm_theft": (
        1.45,
        (
            "Security alert from a small outdoor charging kiosk. Two urgent "
            "pairs of alternating high and low electronic warning chirps, then stop. "
            "Warm and rounded, no shrill siren."
        ),
    ),
}


def fetch(name, path):
    if name in MUSIC:
        seconds, tempo, detail = MUSIC[name]
        compose(name, path, seconds, f"{tempo} BPM. {PALETTE}{detail}")
        return
    seconds, detail = EFFECTS[name]
    args = [
        "text-to-sound-effects",
        "convert",
        "--model-id",
        "eleven_text_to_sound_v3",
        "--duration-seconds",
        str(seconds),
        "--text",
        f"{detail} Single game sound effect, instant attack, dry close-up, silent background. No voice or music.",
    ]
    generate(name, path, seconds, args)


def compose(name, path, seconds, prompt):
    args = [
        "music",
        "compose",
        "--json",
        json.dumps(
            {
                "model_id": "music_v2",
                "force_instrumental": True,
                "music_length_ms": seconds * 1000,
                "prompt": prompt,
            }
        ),
    ]
    generate(name, path, seconds, args)


def generate(name, path, seconds, args):
    print(f"Generating {name} ({seconds}s)", flush=True)
    temp = path.with_suffix(".part.mp3")
    try:
        subprocess.run(
            [
                "elevenlabs",
                *args,
                "--output-format",
                "mp3_44100_128",
                "--retries",
                "0",
                "--output",
                str(temp),
            ],
            check=True,
        )
        if sf.info(temp).duration < seconds * 0.8:
            raise ValueError(f"Short response for {name}")
        temp.replace(path)
    finally:
        temp.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--generate", action="store_true", help="spend credits on missing takes"
    )
    parser.add_argument("names", nargs="*", help="default: all music and effects")
    options = parser.parse_args()
    all_names = [*MUSIC, *EFFECTS]
    names = options.names or all_names
    if not set(names).issubset(all_names):
        parser.error(f"Choose from {', '.join(all_names)}")
    TAKES.mkdir(parents=True, exist_ok=True)
    for name in names:
        path = TAKES / f"{name}.mp3"
        if not path.exists():
            if not options.generate:
                parser.error(f"Missing {path}. Use --generate to spend credits.")
            fetch(name, path)
        if name in MUSIC:
            music_loop(path, LOCAL / f"{name}.ogg", MUSIC[name][1])
        else:
            transients(path)


if __name__ == "__main__":
    main()
