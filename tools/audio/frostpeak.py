"""The Off-Season. Render two original, sample-free Frostpeak loops locally.

    python tools/audio/frostpeak.py

Install tools/audio/requirements.txt first. Seconds here are local to a
phrase. All instrument tails, room reflections and pickups wrap at bar 32.
"""
from pathlib import Path
import argparse
import numpy as np
import pyloudnorm as loudness
import soundfile as sf
from scipy import signal

OUT = Path(__file__).resolve().parents[2] / "assets" / "sounds" / "score"
RATE = 44_100
TAU = 2 * np.pi

# Roots and voice-leading for the comping hand. A A' B A'' in B flat.
VERSE = [
    (34, [53, 57, 60, 62]), (31, [53, 58, 62, 65]),
    (36, [51, 58, 62, 67]), (29, [51, 57, 60, 67]),
    (38, [53, 57, 60, 64]), (31, [53, 59, 62, 68]),
    (36, [51, 55, 58, 62]), (29, [51, 57, 62, 67]),
]
BRIDGE = [
    (39, [55, 58, 62, 65]), (40, [55, 58, 61, 64]),
    (34, [53, 57, 60, 62]), (31, [53, 58, 62, 65]),
    (33, [55, 60, 63, 67]), (38, [54, 60, 63, 69]),
    (31, [53, 58, 62, 69]), (29, [51, 57, 62, 67]),
]
# A dash sustains the preceding attack. Zero damps the bar.
HOOK = [
    "0 65 69 70 - - 74 -", "72 - - 70 - - 65 -",
    "0 67 70 72 - 74 75 -", "72 - - - 0 67 69 -",
    "69 - 72 74 - - 77 -", "74 - 71 - 68 - - -",
    "67 - - 63 67 70 74 -", "72 - - - 0 65 67 69",
]
CLIMB = [
    "79 - - 77 74 - - 70", "73 - 76 - 79 - - -",
    "77 - - 74 - 70 69 -", "67 - - - 0 65 67 70",
    "75 - - 72 75 - 79 -", "78 - 75 72 - - 69 -",
    "70 - - 74 - 77 81 -", "79 - 77 - 75 72 69 -",
]
REPLY = [
    "74 - - 72 - 70 69 -", "67 - 70 - - - 0 65",
    "67 70 - 74 75 - 74 -", "72 - - - 0 0 69 72",
    "77 - - 74 - 72 69 -", "68 - 65 - 62 - 0 59",
    "60 63 67 - 70 - 74 -", "72 - - - 0 0 0 0",
]


def seconds(duration):
    return np.arange(round(duration * RATE)) / RATE


def hz(key):
    return 440 * 2 ** ((key - 69) / 12)


def noise(t, rng, low, high):
    sos = signal.butter(2, [low, high], btype="band", fs=RATE, output="sos")
    sound = signal.sosfilt(sos, rng.standard_normal(t.size))
    return sound / max(np.std(sound), 0.001)


def add(mix, start, take, pan=0.0):
    a = round(start * RATE) % len(mix)
    n = min(len(take), len(mix) - a)
    stereo = take[:, None] * np.sqrt([1 - pan, 1 + pan])
    mix[a : a + n] += stereo[:n]
    mix[: len(take) - n] += stereo[n:]


def instrument(kind, note, length, strength, rng):
    """Soft tines, bowed metal, a plucked double bass and brushed drums."""
    t = seconds(length + (0.145 if kind == "bass" else 0.47))
    phase = TAU * hz(note) * t
    cut = np.exp(-np.maximum(0, t - length) * (42 if kind == "bass" else 17))
    edge = 1 - np.exp(-t * 227)
    if kind == "bass":
        p = phase - 0.51 * np.exp(-t * 35)
        wave = np.sin(p) + 0.512 * np.sin(p * 2 + 0.31) * np.exp(-3.8 * t)
        wave += 0.26 * np.sin(3 * p + 0.367) * np.exp(-6.2 * t)
        wave += noise(t, rng, 104, 1200) * np.exp(-56 * t) * 0.127
        return strength * edge * wave * np.exp(-2.7 * t) * cut
    if kind == "keys":
        bloom = 0.67 * np.exp(-3.8 * t) + 0.231
        bell = np.sin(phase + np.sin(phase * 1.003) * bloom)
        reed = np.sin(phase * 0.999 - 0.68 + 1.5 * np.sin(phase * 2.013) * bloom)
        return 0.54 * strength * (bell + 0.62 * reed) * np.exp(-2.7 * t) * edge * cut
    if kind in ("celesta", "vibes"):
        celesta = kind == "celesta"
        trem = 0.86 + 0.14 * np.sin(30.2 * t)
        wave = np.sin(phase + np.sin(t * 29) * 0.071) * trem
        wave += 0.31 * np.sin(phase * (2.997 if celesta else 4.01)) * np.exp(-8.8 * t)
        wave += 0.087 * np.sin(phase * 5.938) * np.exp(-18.3 * t)
        return strength * wave * np.exp(-(3.6 if celesta else 1.85) * t) * edge * cut
    if kind == "brush":
        sweep = 0.098 * np.exp(-7.8 * t) + 0.233 * np.exp(-39.8 * t)
        sound = noise(t, rng, 780, 6800) * sweep
        sound += 0.206 * np.sin(t * TAU * 196.3) * np.exp(-33 * t)
    elif kind == "bell":
        sound = sum(np.cos(TAU * f * t) for f in (3794, 4678, 5104, 6414, 7403))
        sound = (sound * 0.075 + noise(t, rng, 5780, 14504) * 0.17) * np.exp(-24 * t)
    elif kind == "hat":
        sound = noise(t, rng, 4930, 13540) * (0.125 * np.exp(-22.5 * t) + 0.098 * np.exp(-86 * t))
    else:
        sound = np.sin(2 * np.pi * 52 * t - 3.96 * np.exp(-39 * t)) * np.exp(-11.8 * t)
    return strength * (1 - np.exp(-t * 720)) * cut * sound


def render(fast):
    bpm = 128 if fast else 96
    beat = 60 / bpm
    song = VERSE + VERSE + BRIDGE + VERSE
    lines = (REPLY + HOOK if fast else HOOK + REPLY) + CLIMB + HOOK
    mix = np.zeros((round(len(song) * 4 * beat * RATE), 2))
    rng = np.random.default_rng(811 if fast else 1416)
    swing = 0.594 if fast else 0.643

    for bar, (root, chord) in enumerate(song):
        section = bar // 8
        start = bar * 4
        next_root = song[(bar + 1) % len(song)][0]

        def play(part, when, key, beats, vel, pan=0):
            timing = ((when + start) * beat + rng.normal(0, 0.0052))
            take = instrument(part, key, beat * beats, vel * rng.uniform(0.914, 1.08), rng)
            add(mix, timing, take, pan)

        walking = fast or section == 2
        play("bass", 0, root, 0.91 if walking else 1.641, 0.53)
        play("bass", 2, root + (7 if root < 36 else -5), 0.75, 0.365)
        if walking:
            play("bass", 1, root + (3 if root in (31, 36) else 4), 0.741, 0.35)
            play("bass", 3, next_root + (-1 if bar % 2 else 1), 0.783, 0.316)
        elif bar % 2:
            play("bass", 3 + swing, next_root - 1, 0.294, 0.213)
        pat = [(0, 0.94), (1 + swing, 0.365), (2 + swing, 0.616)] if walking else [(0, 1.27), (2 + swing, 0.866)]
        for when, dur in pat:
            for i, key in enumerate(chord):
                play("keys", when + 0.014 * i, key, dur, 0.135, i * 0.158 - 0.386)

        for j in range(4):
            if j % 2 == 0:
                play("kick", j, 0, 0.41, 0.332 if not j else 0.26)
            else:
                play("brush", j, 0, 0.46, 0.372, -0.17)
            play("hat", j, 0, 0.38, 0.132 if j % 2 else 0.188, 0.294)
            if j % 2 or walking:
                play("hat", j + swing, 0, 0.29, 0.097, 0.384)
            if (bar + 1) % 4 == 0 or (fast and section == 1):
                play("bell", j + swing, 0, 0.32, 0.097, -0.45)
        if fast and bar % 2:
            play("kick", 2 + swing, 0, 0.35, 0.21)
        if bar % 8 == 7:
            play("brush", 3 + swing, 0, 0.21, 0.216, 0.23)

        def grid(k):
            return k // 2 + swing * (k % 2)

        phrase = lines[bar].split()
        assert len(phrase) == 8
        for index, note in enumerate(phrase):
            if note in ("0", "-"):
                continue
            end = index + 1
            while end < 8 and phrase[end] == "-":
                end += 1
            duration = (grid(end) - grid(index)) * 0.86
            # A glockenspiel answers the vibraphone in the third chorus.
            if section != 1 or bar % 2:
                play("vibes", grid(index), int(note), duration, 0.155, 0.117)
                if section == 3 or (section == 0 and bar % 4 == 0):
                    play("celesta", grid(index), int(note) + 12, duration, 0.056, -0.293)
            else:
                play("keys", grid(index), int(note), duration, 0.162, -0.248)

    dry = mix.copy()
    for tap, level in [(0.032, 0.091), (0.067, 0.071), (beat * 0.758, 0.065), (beat * 1.503, 0.035)]:
        mix += np.roll(dry[:, ::-1], round(tap * RATE), axis=0) * level
    mix = np.tanh(0.97 * mix)
    mix *= min(10 ** ((-24 - loudness.Meter(RATE).integrated_loudness(mix)) / 20),
               0.48 / np.max(np.abs(mix)))
    filename = OUT / ("frostpeak-fast.ogg" if fast else "frostpeak.ogg")
    sf.write(filename, mix, RATE, subtype="VORBIS")
    data, rate = sf.read(filename)
    assert rate == RATE and data.shape == mix.shape
    print(filename.name, bpm, "BPM", len(data) / rate, "seconds",
          round(loudness.Meter(rate).integrated_loudness(data), 1), "LUFS")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.parse_args()
    for fast in (False, True):
        render(fast)
