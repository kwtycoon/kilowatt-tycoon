"""Conform the cached Mallard takes to 30 fps. No network or generation.

Write the local dialogue stem and the game's shared caption / bill keys.
Trim the director's track in seconds. Edit the picture and captions in frames.
"""
import argparse
import json
import subprocess

import numpy as np
import pyloudnorm as loudness
import soundfile as sf
from scipy import ndimage, signal

from frostpeak import RATE
from frostpeak_record import CUES, PITCH, TAKES, take

FPS = 30
FRAME = RATE // FPS
# In/out on picture, source in/out, pickup, gain trim (dB), caption starts.
EDITS = {
    "en": [
        (5, 107, .107, 3.285, False, 0, [
            (2, "People kept asking me"), (40, "what I do when the marina freezes over.")]),
        (119, 154, 3.476, 4.612, False, 1, [(119, "Diversify!")]),
        (161, 350, 4.787, 10.646, False, 0, [
            (161, "Turns out people will drive three hours…"),
            (236, "…to experience the weather"),
            (275, "I spent my entire life flying away from.")]),
        (363, 398, 0., 1.093, True, .6, [(363, "Charge your car,")]),
        (421, 461, 1.163, 2.447, True, .6, [(421, "charge your sled,")]),
        (481, 550, 2.494, 4.636, True, .7, [(481, "spend the whole day on the mountain!")]),
        (770, 843, 14.769, 17.659, False, -1.15, [
            (771, "Next year, I’m diversifying somewhere warmer.")]),
    ],
    "fr-CA": [
        (3, 109, .095, 3.68, True, 0, [
            (2, "Le monde me demande"), (51, "ce que je fais quand la marina gèle.")]),
        (116, 155, 2.833, 4.194, False, 1, [(116, "Je me diversifie!")]),
        (159, 354, 4.349, 10.802, False, 0, [
            (159, "Le monde fait trois heures de char"), (214, "pour venir geler ici."),
            (253, "Moi, j’ai passé ma vie à voler vers le sud"), (326, "pour éviter ça.")]),
        (361, 396, 3.791, 5.028, True, .6, [(361, "Branchez votre auto,")]),
        (418, 463, 5.099, 6.562, True, .6, [(418, "branchez votre motoneige,")]),
        (480, 549, 6.647, 8.764, True, .7, [(480, "pis passez la journée sur les pistes!")]),
        (770, 843, 15.532, 18.058, False, -1.15, [
            (771, "L’an prochain, je me diversifie au chaud.")]),
    ],
}
# Leave the sigh after "year" but shorten its unvoiced middle. Keep the
# delivery flat right up to the cut without speeding through the last word.
SIGH = (15.535, 15.735)


def stem(locale):
    actors = []
    for pickup in [False, True]:
        root, _ = take(locale, pickup=pickup)
        s, rate = sf.read(root.with_suffix(".mp3"))
        assert rate == RATE and s.ndim == 1
        actors.append(s)
    voice = np.zeros(30*RATE)
    meter = loudness.Meter(RATE)
    captions = []
    for start, end, a, b, pickup, gain, titles in EDITS[locale]:
        clip = actors[pickup][round(a*RATE):round(b*RATE)]
        if locale == "en" and start == 770:
            x, y = (round((t-a)*RATE) for t in SIGH)
            w = round(.015*RATE)
            clip = np.concatenate((clip[:x], np.linspace(1., 0., w)*clip[x:x+w]
                                   + np.linspace(0., 1., w)*clip[y:y+w], clip[y+w:]))
        n = (end-start)*FRAME
        tempo = len(clip)/(n - .014*RATE)
        if not .89 < tempo < 1.16:
            raise ValueError(f"Retime the edit at frame {start}, needed {tempo:.2f}x")
        fmt = ["-ar", str(RATE), "-ac", "1", "-f", "f32le"]
        audio = subprocess.check_output([
            "ffmpeg", "-nostdin", "-loglevel", "error", *fmt, "-i", "-",
            "-af", f"highpass=f=79,atempo={tempo:.6f}", *fmt, "-",
        ], input=clip.astype("<f4").tobytes())
        data = np.frombuffer(audio, dtype="<f4")[:n].astype(float)
        if n - len(data) > RATE*.075 or not np.isfinite(data).all():
            raise ValueError(f"Incomplete dialogue at {start}")
        data[:250] *= np.linspace(0, 1, 250)
        data[-580:] *= np.linspace(1, 0, 580)
        data *= 10**((-19.0 + gain - meter.integrated_loudness(data))/20)
        voice[start*FRAME:start*FRAME+len(data)] = data
        for i, (at, title) in enumerate(titles):
            limit = titles[i+1][0] if i+1 < len(titles) else min(end+3, 843)
            captions.append((at, limit, title))
        print(f"{start:03d}–{end:03d}  {tempo:.3f}x  {titles[0][1]}")
    return voice, captions


def performance(voice, captions):
    # A beak has one degree of freedom. Use the voiced band to separate
    # syllables from sibilants, leading each attack by about one frame.
    sos = signal.butter(3, [125, 1670], fs=RATE, btype="band", output="sos")
    voiced = signal.sosfilt(sos, voice).reshape((-1, FRAME))
    rms = np.mean(np.square(voiced), axis=1)**.5
    jaw = np.clip((np.sqrt(rms) - .067)/.399, 0., 1.)
    jaw = ndimage.gaussian_filter1d(jaw, .59)
    jaw = .66*jaw + .34*np.roll(jaw, -1)
    cues = []
    for a, b, line in captions:
        keys = np.rint(jaw[a:b]*100).astype(int).tolist()
        if max(keys) < 25 or (cues and a < cues[-1][1]):
            raise ValueError(f"Silent or overlapping subtitle {line}")
        cues.append([a, b, line, keys])
    return "[\n  "+",\n  ".join(json.dumps(c, ensure_ascii=False, separators=(",", ":")) for c in cues)+"\n]\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("locale", choices=PITCH)
    parser.add_argument("--check", action="store_true", help="Check the existing cue sheet without rewriting")
    args = parser.parse_args()
    track, titles = stem(args.locale)
    script = CUES / f"dialogue.{args.locale}.json"
    keys = performance(track, titles)
    if args.check:
        assert script.read_text(encoding="utf-8") == keys, "Cue sheet needs updating"
    else:
        sf.write(TAKES / f"mallard-{args.locale}.wav", track, RATE, subtype="FLOAT")
        script.write_text(keys, encoding="utf-8")
