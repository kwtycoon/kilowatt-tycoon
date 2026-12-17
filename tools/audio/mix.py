"""Loop and level the score, then measure the reference transients for the game synth."""

import numpy as np
import pyloudnorm as pyln
import soundfile as sf
from scipy import signal

# First downbeat in seconds and number of whole bars for the selected performances.
# Recheck after generating new takes. The first 8 bars of Normal are a quiet intro.
CUTS = {"normal": (20, 16), "fast": (0, 24)}


def music_loop(source, output, tempo, *, cut=None):
    data, rate = sf.read(source, always_2d=True)
    # The legacy pair has second-based edits. The station score uses bar numbers.
    if cut is None:
        start, bars = CUTS[source.stem]
        start *= rate
    else:
        first, bars = cut
        start = round(first * 240 / tempo * rate)
    length = round(bars * 4 * 60 / tempo * rate)
    overlap = round(0.12 * rate)
    end = start + length
    if end + overlap > len(data) or data.shape[1] != 2:
        raise ValueError("Check the cut and stereo source length")
    audio = data[start:end].copy()
    fade = np.linspace(0, np.pi / 2, overlap)[:, None]
    if cut and start >= overlap:
        # Dissolve into the pickup so the attack on beat one is untouched.
        audio[-overlap:] *= np.cos(fade)
        audio[-overlap:] += data[start - overlap : start] * np.sin(fade)
    else:
        # No pickup. Carry the previous chord through the first downbeat.
        attack = round(0.008 * rate)
        audio[:attack] *= np.sin(np.linspace(0, np.pi / 2, attack))[:, None] ** 2
        audio[:overlap] += data[end : end + overlap] * np.cos(fade) ** 2
    level = pyln.Meter(rate).integrated_loudness(audio)
    target, peak = (-24, 0.48) if cut else (-26, 0.35)
    audio *= min(10 ** ((target - level) / 20), peak / np.max(np.abs(audio)))
    if not np.isfinite(audio).all() or np.max(np.abs(audio)) < 0.01:
        raise ValueError("Invalid music level")
    sf.write(output, audio, rate, subtype="VORBIS")
    print(f"{output.name}: {length / rate:g}s, {tempo} BPM")


def transients(source):
    """Read off onset times and partials in 20 ms windows for src/audio/effects.rs."""
    data, rate = sf.read(source, always_2d=True)
    mono = data.mean(axis=1)
    window = round(rate * 0.02)
    print(f"{source.stem}: time, dBFS, strongest partials (Hz)")
    for start in range(0, len(mono) - window + 1, window):
        chunk = mono[start : start + window]
        rms = np.sqrt(np.mean(chunk**2))
        if rms < 0.01:
            continue
        spectrum = abs(np.fft.rfft(chunk * np.hanning(window), n=rate))
        peaks = signal.find_peaks(spectrum, distance=50)[0]
        top = peaks[np.argsort(-spectrum[peaks])[:4]]
        print(f"{start / rate:.2f}  {20 * np.log10(rms):5.1f}  {top}")
