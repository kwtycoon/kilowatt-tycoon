"""Canal Street. Two instrumental loops for the café and the evening rush."""

import numpy as np
import pyloudnorm
import soundfile as sf

from frostpeak import OUT, RATE, TAU, add, hz, instrument, noise, seconds

# Four bars of D major, a turn to the relative minor and a turnaround.
# Keep the melody above the little offbeat guitar strokes.
CHANGES = [
    (38, (54, 57, 61, 64)), (35, (54, 57, 62, 66)),
    (40, (55, 59, 62, 66)), (33, (55, 59, 61, 64)),
    (38, (54, 57, 61, 64)), (37, (53, 57, 60, 64)),
    (36, (52, 55, 59, 62)), (33, (55, 58, 61, 64)),
]
BRIDGE = [
    (35, (54, 57, 62, 66)), (42, (52, 58, 61, 65)),
    (35, (54, 57, 62, 66)), (33, (55, 59, 61, 64)),
    (31, (54, 59, 62, 66)), (42, (52, 57, 61, 64)),
    (40, (55, 59, 62, 66)), (33, (55, 59, 62, 64)),
]
# Eighth-note starts. A dash lets the note ring, a dot leaves space.
CAFE = [
    ". . 69 71 73 - 76 -", "74 - - . 71 - 69 .",
    ". 67 71 74 - 78 - -", "76 - . 73 - 71 . .",
    "69 - 66 64 - 66 - .", ". 65 69 72 - - 76 .",
    "74 - - 71 67 . 64 -", ". 67 70 - 73 - . .",
]
BRIDGE_RUSH = [
    "78 . 76 74 . 71 - .", "70 73 . 76 - . 73 -",
    "74 - 71 . 66 - . 64", ". . 67 69 73 - . .",
    "71 . . 74 78 - 79 .", "76 73 . . 69 - . .",
    ". 67 71 . 74 78 - .", "76 - 74 73 - . 69 .",
]


def guitar(note, duration, strength, rng):
    t = seconds(duration + 0.22)
    phase = TAU * hz(note) * t + 0.24 * np.exp(-40 * t)
    string = np.sin(phase) + 0.55 * np.sin(phase * 2.0004) * np.exp(-6 * t)
    string += 0.35 * np.sin(phase * 3.0018) * np.exp(-9 * t)
    string += 0.18 * noise(t, rng, 600, 2900) * np.exp(-110 * t)
    release = np.exp(-np.maximum(t - duration, 0) * 42)
    return strength * string * (1 - np.exp(-570 * t)) * np.exp(-3.3 * t) * release


def render(fast):
    bpm = 120 if fast else 96
    beat = 60 / bpm
    rng = np.random.default_rng(8120 if fast else 8096)
    bars = CHANGES + BRIDGE + CHANGES
    mix = np.zeros((round(4 * len(bars) * beat * RATE), 2))
    for bar, (root, chord) in enumerate(bars):
        def play(part, when, note, duration, strength, pan=0):
            gain = strength * rng.uniform(0.93, 1.07)
            at = (4 * bar + when) * beat + rng.normal(0, 0.004)
            sound = (guitar(note, duration * beat, gain, rng) if part == "guitar"
                     else instrument(part, note, duration * beat, gain, rng))
            add(mix, at, sound, pan)

        # Bossa bass and a two-bar clave. The 2x version anticipates the
        # next downbeat with the next chord's bass and an extra muted stroke.
        play("bass", 0, root, 1.28, 0.24)
        play("bass", 2, root + (7 if root < 38 else -5), 1.12, 0.19)
        if fast or bar % 4 == 3:
            play("bass", 3.5, bars[(bar + 1) % len(bars)][0], 0.37, 0.135)
        for hit in (0, 2):
            play("kick", hit, 0, 0.28, 0.22)
        for tick in range(8):
            play("hat", tick / 2, 0, 0.16, 0.14 if tick % 2 else 0.052, 0.33)
        for hit in ([1, 2.5] if bar % 2 else [0.5, 2, 3.5]):
            play("brush", hit, 0, 0.12, 0.19, -0.21)
        for hit in ([0.5, 1.75, 2.5, 3.5] if fast else [0.5, 1.5, 3]):
            for i, note in enumerate(chord):
                play("guitar", hit + 0.013 * i, note, 0.31, 0.049, -0.35)
        if fast or bar >= 16:
            for note in chord[1:]:
                play("keys", 0, note, 1.74, 0.063, 0.29)
        lead = "guitar" if (bar // 8 == 1) != fast else "keys"
        phrase = (BRIDGE_RUSH if 8 <= bar < 16 else CAFE)[bar % 8].split()
        for i, note in enumerate(phrase):
            if note in (".", "-"):
                continue
            end = i + 1
            while end < 8 and phrase[end] == "-":
                end += 1
            play(lead, i / 2, int(note), (end - i) * 0.47, 0.175, 0.09)
            if bar >= 16 and i % 2 == 0:
                play("vibes", i / 2 + 0.017, int(note) - 12, 0.54, 0.085, -0.21)

    dry = mix.copy()
    for delay, gain in [(0.028, 0.084), (0.061, 0.063), (beat * 0.75, 0.083), (beat * 1.5, 0.046)]:
        mix += np.roll(dry[:, ::-1], round(delay * RATE), axis=0) * gain
    meter = pyloudnorm.Meter(RATE)
    mix *= min(10 ** ((-24 - meter.integrated_loudness(mix)) / 20), 0.48 / np.max(np.abs(mix)))
    filename = OUT / ("canal-street-fast.ogg" if fast else "canal-street.ogg")
    sf.write(filename, mix, RATE, subtype="VORBIS")
    data, rate = sf.read(filename)
    assert rate == RATE and data.shape == mix.shape
    print(filename.name, bpm, "BPM", len(data) / rate, "seconds",
          round(meter.integrated_loudness(data), 1), "LUFS")


if __name__ == "__main__":
    for fast in (False, True):
        render(fast)
