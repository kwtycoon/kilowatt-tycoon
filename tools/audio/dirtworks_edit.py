"""Conform the dialogue to the action. Reads cached ElevenLabs audio only."""
import argparse
import json
import re
import subprocess
import wave

import numpy as np

from dirtworks import OPENING, SCRIPT, TAKES, VOICES, original, pickup, take

RATE = 48000
FPS = 30
# Preserve the original performance from the start of the walking shot.
# Source cue indices, inclusive, then first and one-past-last timeline frames.
BEATS = {
    "en": [(4, 5, 346, 504), (6, 7, 515, 672), (8, 8, 754, 806)],
    "fr-CA": [(4, 5, 340, 511), (6, 6, 523, 577), (7, 7, 587, 670), (8, 8, 748, 805)],
}

# Pickup edits (source in/out in seconds, timeline in/out in frames, trim).
# The last line in each comes from Pat's own take. Use the second, shorter
# reading. The guide has the correct timestamps for this reading only.
INTRO = {
    "en": [
        (0.053, 1.884, 4, 60, 0.94),
        (2.055, 4.103, 63, 126, 1.10),
        (4.368, 5.562, 135, 173, 0.97),
        (5.925, 7.518, 184, 234, 0.76),
        (1.398, 2.501, 278, 312, 0.94),
    ],
    "fr-CA": [
        (0.000, 1.730, 3, 54, 1.38),
        (1.903, 4.481, 55, 128, 1.54),
        (4.781, 6.698, 129, 182, 1.31),
        (7.081, 9.120, 183, 240, 2.04),
        (1.564, 2.642, 278, 312, 0.51),
    ],
}


def extract(path):
    raw = subprocess.check_output(["ffmpeg", "-loglevel", "error", "-nostdin",
                                   "-i", str(path), "-ar", str(RATE), "-ac", "1", "-f", "f32le", "-"])
    return np.frombuffer(raw, dtype="<f4")


def speed(segment, tempo):
    if tempo == 1:
        return segment.copy()
    if not 0.87 <= tempo <= 1.18:
        raise ValueError(f"Reconsider delivery, required tempo {tempo:g}")
    fmt = ["-ar", str(RATE), "-ac", "1", "-f", "f32le"]
    raw = subprocess.check_output(["ffmpeg", "-loglevel", "error", *fmt,
                                   "-i", "-", "-af", f"atempo={tempo}", *fmt, "-"],
                                  input=segment.tobytes())
    return np.frombuffer(raw, dtype="<f4").copy()


def ranges(cues, alignment):
    text = "".join(alignment["characters"])
    a = alignment["character_start_times_seconds"]
    b = alignment["character_end_times_seconds"]
    pos = 0
    out = []
    for _, _, line, _ in cues:
        start = text.index(line, pos)
        pos = start + len(line)
        out.append((a[start], b[pos - 1], range(start, pos)))
    return out


def articulate(samples, at, alignment, indices, local):
    # Keep an open vowel through its voiced portion. The energy envelope
    # handles plosive closures and breaths between words in either language.
    chars = alignment["characters"]
    vowels = []
    for start, end in ((i, i + 1) for i in indices):
        raw = chars[start].lower()
        if not re.match("[aàâeéèêëiïîoôœuùûy]", raw):
            continue
        a = local(alignment["character_start_times_seconds"][start])
        b = local(alignment["character_end_times_seconds"][end - 1])
        rounded = raw in "oôœuùû" or "".join(chars[start:start+2]) in ("au", "ou")
        vowels.append((a, b, rounded))
    energy = []
    for frame in at:
        i = round((frame + 0.5) * RATE / FPS)
        part = samples[max(0, i-1024):i+1024]
        energy.append(np.sqrt(np.mean(part * part)))
    level = max(1e-5, np.percentile(energy, 83))
    poses = []
    for idx, frame in enumerate(at):
        if frame in (at.start, at.stop - 1):
            poses.append([0., 0.])
            continue
        vowel = max((1 - max(0, a - frame, frame - b) / 1.3, rounded)
                    for a, b, rounded in vowels)
        e = min(1, (energy[idx] / level)**0.67)
        opening = e * (0.58 + 0.36 * max(0., vowel[0]))
        rounded = opening * 0.85 * max(0., vowel[0]) if vowel[1] else 0.
        poses.append([opening - rounded, rounded])
    poses = np.array(poses)
    keys = []
    for i in range(1, len(at)-1):
        value = 0.20 * poses[i-1] + 0.6 * poses[i] + 0.20 * poses[i+1]
        wide, rounded = map(int, np.rint(value * 10))
        keys.append([i, wide, rounded])
    return [key for i, key in enumerate(keys)
            if i == 0 or i == len(keys)-1 or not keys[i-1][1:] == key[1:] == keys[i+1][1:]]


def seam(samples, t):
    """Find a quiet cut between words, even when a timestamp covers a breath."""
    energy = np.mean(samples[:len(samples)//480*480].reshape(-1, 480)**2, axis=1)
    center = round(t*100)
    q = min(range(center-36, center+37), key=lambda i:
            np.mean(energy[i-6:i+6]) + 0.0000000002 * (i-center)**2)
    return (q + 0.5)/100


def opening(locale, timeline):
    cues = [[0, 0, line, []] for line in OPENING[locale]]
    for pat in (False, True):
        root, alignment = pickup(locale, False, pat=pat)
        actor = extract(root.with_suffix(".mp3"))
        group = cues[-1:] if pat else cues[:-1]
        edits = INTRO[locale][-1:] if pat else INTRO[locale][:-1]
        for cue, (_, _, letters), (a, b, frame, limit, trim) in zip(
                group, ranges(group, alignment), edits, strict=True):
            tempo = max(1., (b - a) / ((limit - frame) / FPS - 0.024))
            audio = speed(actor[round(a*RATE):round(b*RATE)], tempo)
            edge = np.sin(np.linspace(0., np.pi/2, 410))**2
            audio[:len(edge)] *= edge
            audio[-len(edge):] *= edge[::-1]
            offset = frame * (RATE // FPS)
            if offset + len(audio) > limit * (RATE // FPS):
                raise ValueError("Pickup exceeded its edit")
            timeline[offset:offset+len(audio)] = audio * trim

            def local(t):
                return frame + (t - a) * FPS / tempo

            cue[:2] = [frame, limit]
            cue[3] = articulate(timeline, range(frame, limit), alignment, letters, local)
            cue[2] = cue[2].replace("YELL", "yell").replace("CRIE", "crie")
            if pat:
                cue.append("Pat")
            print(f"{frame:03d}–{limit:03d} ({tempo:.3f}x) {cue[2]}")
    return cues


def edit(locale, score):
    root, alignment = take(locale, False)
    actor = extract(root.with_suffix(".mp3"))
    cues = original(locale)
    lines = ranges(cues, alignment)
    timeline = np.zeros(RATE * 30, dtype="<f4")
    for first, last, frame, limit in BEATS[locale]:
        a = max(0., lines[first][0] - 0.085)
        b = min(len(actor)/RATE, lines[last][1] + 0.115)
        if first:
            a = max(a, (lines[first-1][1] + lines[first][0])/2)
        if last < len(cues)-1:
            b = min(b, (lines[last][1] + lines[last+1][0])/2)
        # Use a quiet seam between adjacent phrases. Several word
        # boundaries include the pause after the last syllable.
        if locale == "en":
            if first:
                a = seam(actor, (lines[first-1][1] + lines[first][0])/2)
            if last < len(cues)-1:
                b = seam(actor, (lines[last][1] + lines[last+1][0])/2)
        if locale == "fr-CA" and last == 8:
            b -= 0.278
        # Preserve the natural reading rate. Only fit lines that would
        # otherwise cover an impact or run into the next line.
        tempo = max(1., (b - a) / ((limit - frame) / FPS - 0.036))
        portion = speed(actor[round(a*RATE):round(b*RATE)], tempo)
        edge = np.sin(np.linspace(0., np.pi/2, 820))**2
        portion[:len(edge)] *= edge
        portion[-len(edge):] *= edge[::-1]
        i = frame * (RATE // FPS)
        if i + len(portion) > limit * (RATE // FPS):
            raise ValueError("Voice exceeded its edit")
        timeline[i:i+len(portion)] = portion

        def local(t):
            return frame + (t - a) * FPS / tempo

        for index in range(first, last + 1):
            start = frame if index == first else round(local(lines[index][0]))
            end = limit if index == last else round(local(lines[index+1][0]))
            keys = articulate(timeline, range(start, end), alignment, lines[index][2], local)
            cues[index][0:2] = [start, end]
            cues[index][3] = keys
            print(f"{start:03d}–{end:03d} ({tempo:.3f}x) {cues[index][2]}")
    cues = opening(locale, timeline) + cues[4:]
    # Save a clean, aligned mono stem for the editor. Normalize it at mix time.
    wav = TAKES / f"ant-{locale}.wav"
    with wave.open(str(wav), "wb") as out:
        out.setparams((1, 2, RATE, 0, "NONE", ""))
        out.writeframes(np.rint(timeline.clip(-1, 1) * 32767).astype("<i2").tobytes())
    if score:
        name = "dialogue.fr-CA.json" if locale == "fr-CA" else "dialogue.json"
        rows = [json.dumps(cue, separators=(",", ":"), ensure_ascii=False) for cue in cues]
        (SCRIPT / name).write_text("[\n  " + ",\n  ".join(rows) + "\n]\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--score", action="store_true", help="Update frame marks, captions and mouth keys")
    args = parser.parse_args()
    for locale in VOICES:
        edit(locale, args.score)

