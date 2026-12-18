"""Conform the campaign's existing singers and announcer to Mallard's getaway."""
import subprocess

import numpy as np
import pyloudnorm as loudness
from scipy import signal
import soundfile as sf
from frostpeak import RATE, TAU
from frostpeak_record import TAKES


def tempo(voice, speed):
    fmt = ["-f", "f32le", "-ar", str(RATE), "-ac", "1"]
    raw = subprocess.check_output([
        "ffmpeg", "-nostdin", "-loglevel", "error", *fmt, "-i", "-",
        "-af", f"highpass=f=73,atempo={speed}", *fmt, "-",
    ], input=voice.astype("<f4").tobytes())
    return np.frombuffer(raw, dtype="<f4").astype(float)


def signoff(mix, locale, extended):
    """Leave the last line intact at 28.10. Drop onto Brian or the chorus."""
    song, rate = sf.read(TAKES / "theme.mp3")
    if song.shape[1] != 2 or len(song) < rate*15:
        raise ValueError("Incomplete Kilowatt Tycoon jingle")
    raw, hz = sf.read(TAKES / f"offer-{locale}.mp3")
    if hz != RATE or raw.ndim != 1:
        raise ValueError("Expected a mono campaign announcer recording at 44.1 kHz")
    fr = locale == "fr-CA"
    n = lambda t: round(t*RATE)
    mix[n(28.1):] *= .49 if extended else .43
    if extended:
        mix = np.pad(mix, ((0, n(3)), (0, 0)))
        # Match Service Shift: take one beat out of the held vowel,
        # crossfade at maximum correlation, keep the full brass answer.
        left = round(rate*11.72)
        right = left + round(rate*60/126)
        width = round(rate*.054)
        mono = song.mean(axis=1)
        right += max(range(-92, 93), key=lambda d: np.dot(
            mono[left:left+width], mono[right+d:right+d+width]))
        w = np.sin(.25*TAU*np.linspace(0, 1, width))[:, None]**2
        join = (1-w)*song[left:left+width] + w*song[right:right+width]
        song = np.concatenate((song[round(10.156*rate):left], join, song[right+width:]))
        announcer = 30.49
    else:
        song = song[round(13.235*rate):round(15.135*rate)]
        announcer = 28.122
    song = signal.resample_poly(song, RATE//300, rate//300, axis=0)[:len(mix)-n(28.1)]
    t = np.arange(len(song))/RATE
    gain = np.interp(t, [0., .012, 2.193, 2.388, 4.86], [0., .739, .74, .313, .301]) if extended else np.interp(
        t, [0., .016, .23, .378, 1.52, 1.876], [0., .403, .38, .289, .326, 0.])
    mix[n(28.1):n(28.1)+len(t)] += song*gain[:, None]
    a,b = (.057, 2.516) if fr else (.023, 2.339)
    voice = raw[n(a):n(b)]
    if not extended and fr:
        # Tighten the little intake before “c'est gratuit”, not the syllables.
        voice = np.concatenate((voice[:n(1.562)], voice[n(1.619):]))
    voice = tempo(voice, max(1., len(voice)/(len(mix)-n(announcer+.046))))
    if len(voice) > len(mix)-n(announcer):
        raise ValueError("The offer overruns the picture")
    voice[:180] *= np.linspace(0., 1., 180)
    voice[-365:] *= np.linspace(1., 0., 365)
    voice *= 10**((-18.4-loudness.Meter(RATE).integrated_loudness(voice))/20)
    mix[n(announcer):n(announcer)+len(voice)] += voice[:,None]
    # A compact two-octave drum hit as the plate locks into place. Keep
    # this separate from the much larger, noisier impact on the snow.
    t = np.arange(n(.349))/RATE
    phase = TAU*(49*t+2.88*(1.-np.exp(-39*t)))
    low = (np.sin(phase)+.41*np.sin(2*phase)+.174*np.sin(4.017*phase))
    low *= (1.-np.exp(-333*t))*np.exp(-15.*t)
    at = n(30.04 if extended else 28.1)
    mix[at:at+len(t)] += .287*low[:, None]
    return mix
