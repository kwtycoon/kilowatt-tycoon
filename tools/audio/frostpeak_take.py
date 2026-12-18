"""The Off-Season. Local stereo effects and score for a native rehearsal.

Run with the same Python environment as frostpeak.py. All cues are in
the thirty-second script's timecode, including when exporting the ending.
"""
import argparse
from pathlib import Path

import numpy as np
import pyloudnorm as loudness
import soundfile as sf
from scipy import ndimage, signal

from frostpeak_record import TAKES, studio
from frostpeak_tag import signoff
from frostpeak import OUT, RATE, TAU, instrument, noise, seconds


def ease(t, a, b):
    x = np.clip((t - a) / (b - a), 0, 1)
    return x*x*(3-2*x)


def edge(t, attack, release):
    return ease(t, 0, attack) * ease(t, t[-1], t[-1]-release)


def phase(freq):
    return np.cumsum(freq) * (TAU / RATE)


class Soundstage:
    def __init__(self):
        self.rng = np.random.default_rng(92412)
        self.mix = np.zeros((RATE*30, 2))

    def cue(self, start, take, pan=0., gain=1.):
        a = round(RATE * start)
        length = min(len(take), len(self.mix) - a)
        pos = np.stack([1-pan, 1+pan], axis=-1)
        self.mix[a:a+length] += (take[:, None] * np.sqrt(pos))[:length] * gain

    def hiss(self, t, low, high):
        return noise(t, self.rng, low, high)

    def music(self, start, file, bars, gain, release):
        data, rate = sf.read(OUT / file)
        assert rate == RATE
        stop = round(bars * RATE)
        a = round(start * RATE)
        self.mix[a:a+stop] += data[:stop] * edge(seconds(bars), .012, release)[:, None] * gain

    def air(self):
        # Crossed gusts in the trees, the idler, then each chair over it.
        t = seconds(25.16)
        gust = .74 + .24*np.cos(2.37*t) + .29*ease(t, 18.8, 19.71)
        for sign in [-1, 1]:
            wind = .014*self.hiss(t, 95, 432) + .005*self.hiss(t, 504, 1920)
            wind += .003*self.hiss(t, 2050, 5650)*(.55+.37*np.sin(t*3+sign))
            self.cue(0, gust*wind*edge(t, .25, .17), .78*sign)
        self.cue(0, np.sin(TAU*83.3*t + .34*np.sin(t*12.4))*edge(t, .2, .18), -.33, .006)
        for i in np.arange(.44, 24.8, 2.939):
            for n in range(3):
                q = seconds(.21)
                thunk = np.sin(TAU*152*q)*np.exp(-q*24)
                thunk += (.25*self.hiss(q, 632, 1266) + .1*np.sin(q*TAU*784))*np.exp(-q*39)
                self.cue(i + n*.081, thunk*edge(q, .006, .052), -.38, .047/(1+n*.5))

    def call(self, at, pitch, span, pan, volume):
        # Two resonant bands over a short, slightly unstable reed. Taper
        # pitch and breath independently. A quiet return off the far slope.
        t = seconds(span)
        s = t/span
        f = pitch * np.interp(s, [0,.12,.29,.67,.85,1], [.53,1.06,1,.854,.67,.37])
        jitter = .006*self.hiss(t, 27, 79)
        a = phase(f*(1+.018*np.sin(85*t)+jitter))
        voice = np.zeros_like(t)
        for j in range(1,12):
            a1 = np.exp(-((f*j-791)/311)**2)
            a2 = np.exp(-((f*j-1411)/417)**2)
            voice += np.sin(a*j+.21*j*j)*(.12/j+.78*a1+.38*a2)/np.sqrt(j)
        honk = np.tanh(voice*1.95) + .104*self.hiss(t, 540, 2805)
        honk *= edge(t, span*.18, span*.54) * (.8+.2*np.cos(103*t))
        self.cue(at, honk, pan, volume)
        self.cue(at+.191, honk, -pan, volume*.164)

    def birds(self):
        self.call(19.08, 338, .341, -.514, .151)
        self.call(19.48, 381, .283, -.327, .106)
        self.call(20.03, 314, .334, .141, .073)
        self.call(21.638, 412, .217, .071, .087)
        self.call(22.63, 344, .313, .673, .042)
        for n in range(14):
            t = seconds(.165)
            body = self.hiss(t, 132, 437) + .41*self.hiss(t, 1701, 3720)
            loud = max(.21, np.sin(np.pi*n/14))
            self.cue(19.7+n*.243, body*edge(t,.06,.103), .48*(n/7-1), .028*loud)

    def slide(self):
        t = seconds(.559)
        # The fast little sticks and releases of a loaded timber joint.
        f = 211+177*ease(t, .02, .298)-167*ease(t,.281,.559)
        pulses = np.maximum(0, np.sin(phase(16+21*t)))**4
        angle = phase(f*(1+.071*pulses+.016*self.hiss(t,21,55)))
        groan = np.sin(angle)+.311*np.sin(2.02*angle)+.256*self.hiss(t,333,1002)
        self.cue(24.295, groan*(.16+pulses)*edge(t,.141,.153), .157, .08)
        for side in [-1, 1]:
            t = seconds(.765)
            rustle = self.hiss(t, 165, 801) + .26*self.hiss(t, 1510, 7530)
            self.cue(24.426, rustle*ease(t,0,.737)**1.86*edge(t,.08,.112), .78*side,.074)
        # The belly of the thump and the short cracking lip arrive together.
        t = seconds(.455)
        drop = np.sin(phase(49+82*np.exp(-21*t))) + .49*self.hiss(t, 42, 141)
        self.cue(25.005, drop*np.exp(-t*8.7)*edge(t,.012,.117), 0, .42)
        for i in range(19):
            t = seconds(.19)
            crunch = .4*self.hiss(t, 380, 1000)+.19*self.hiss(t, 1911, 7235)
            self.cue(25.01+self.rng.random()**2*.19, crunch*np.exp(-26*t)*edge(t,.006,.064),
                     self.rng.uniform(-.78,.78), .107)
        # Leave space for the stare. No music, wind, or reverb over the beat.
        t = seconds(2.323)
        for side in [-.73,.73]:
            self.cue(25.777, self.hiss(t,180,827)*edge(t,.43,.16), side, .004)
        for start in [25.849,27.902]:
            t = seconds(.168)
            self.cue(start, self.hiss(t,620,2740)*edge(t,.024,.102), .23, .019)

    def sled(self, start, duration, gain):
        # Electric motor and drive belt. The blade-passing frequency and
        # spray both follow the programmed acceleration on the last shot.
        t = seconds(duration)
        ride = t/duration
        pan = -.37 + 1.33*ease(ride,.55,.938)
        speed = (1.58+10.38*t) * (1-.279*ease(ride,.73,.914))
        rotor = phase(118+speed*31)
        pulse = phase(speed/.073)
        motor = .51*np.sin(rotor)+.21*np.sin(2*rotor)+.13*np.sin(3*rotor)
        track = np.sin(pulse)*.33+(.64+.21*np.sin(pulse))*self.hiss(t,86,381)
        spray = self.hiss(t,998,5120) * (.24+.09*np.sin(t*41))
        body = (track+spray)*edge(t,.09,duration*.194)+motor*edge(t,.047,duration*.29)
        self.cue(start, body*(.95-.73*ease(ride,.706,.97)), pan,gain)

    def tour(self):
        self.music(4.05, 'frostpeak-fast.ogg', 15., 1.18, .207)
        self.sled(8.55,1.954,.055)
        self.sled(16.13,1.723,.044)
        for start, pitch, pan in [(13.406,410,-.38),(15.34,590,.342)]:
            for n in range(2):
                t = seconds(.161)
                snap = np.sin(t*TAU*pitch) + .66*self.hiss(t, 961,6070)
                self.cue(start+n*.089, snap*edge(t,.003,.088)*np.exp(-33*t), pan, .16/(1+.62*n))
            self.cue(start+.178,instrument('vibes',79 if pitch<500 else 82,.117,.099,self.rng),pan)

    def score(self, voice):
        # Eight bars of live swing. Save the band's brass button for the
        # escape, so the migrating flock really does interrupt the pitch.
        band, rate = sf.read(studio("band", False), always_2d=True)
        assert rate == RATE and len(band) >= RATE*16
        for start, offset, span, gain in [(3.975, 0., 14.98, .574)]:
            t = seconds(span)
            i, k = round(offset*RATE), round(start*RATE)
            env = edge(t, .015, .13) * gain
            env *= 1. - .31*voice[k:k+len(t)]
            self.mix[k:k+len(t)] += band[i:i+len(t)] * env[:, None]
        # Put a call-and-response on the upright player's offbeats. Leave
        # bars five and six open for the charging handles to play the tune.
        for beat, chord in [(0, [59, 62, 64, 69]), (1.66, [57, 62, 66]), (2, [59, 64, 69]),
                            (4.66, [55, 59, 61, 66]), (7, [54, 59, 64, 69]),
                            (8.66, [59, 62, 64]), (12, [55, 59, 61, 66]),
                            (15.66, [54, 59, 64]), (16, [59, 62, 64, 69]),
                            (25.66, [57, 62, 66]), (28.66, [55, 59, 61, 66]),
                            (30, [54, 59, 62, 69])]:
            for j, key in enumerate(chord):
                self.cue(4.+beat*60/128+j*.008, instrument("keys", key, .169, .061, self.rng), -.27)
        for beat, key in [(0, 79), (.67, 83), (1, 81), (2, 78), (6.66, 76), (7, 78),
                          (14.66, 76), (15, 78), (16, 79), (25.66, 76), (26, 78)]:
            self.cue(4.+beat*60/128, instrument("vibes", key, .116, .074, self.rng), .32)

    def spot(self, name, at, gain, pan=0., *, to=None, speed=1., trim=0., limit=None):
        source, rate = sf.read(studio(name, False), always_2d=True)
        clip = source[round(trim*rate):None if limit is None else round(limit*rate)].mean(axis=1)
        # Pitch with the change of scale between car and trail hardware.
        dry = signal.resample(clip, round(len(clip)*RATE/(rate*speed)))
        t = np.arange(len(dry))/RATE
        pos = pan if to is None else pan + (to-pan)*ease(t, 0, t[-1])
        self.cue(at, dry*edge(t, .008, .055), pos, gain)

    def locations(self):
        self.spot("boots", .12, .27, -.63, to=.44)
        self.spot("skids", 7.386, .153, -.74, to=.67, speed=1.13)
        self.spot("turn", 9.991, .253, .17, speed=.86)
        for at, pitch, pan in [(13.406, 1., -.28), (15.34, 1.213, .29)]:
            self.spot("coupler", at-.778/pitch, .483, pan, speed=pitch)
            self.cue(at+.121, instrument('vibes', 79 if pitch==1. else 83, .158, .105, self.rng), pan)
        self.spot("boots", 15.956, .48, -.23, to=.071)
        self.spot("skids", 15.89, .097, .65, to=-.57, speed=.929)
        # Two calls, a quiet reply, and the straggler now on screen.
        self.spot("calls", 18.98, 1.08, -.46, to=-.16, speed=.89, limit=.91)
        self.spot("calls", 20.035, .463, -.08, speed=.838, trim=1.52, limit=2.19)
        self.spot("flock", 19.247, 2.28, -.78, to=.61, speed=.839)
        self.spot("calls", 21.425, .887, .12, speed=1.12, trim=.83, limit=1.533)
        self.spot("calls", 22.319, .254, .716, trim=1.52, limit=2.19)
        self.roof_drop()
        self.spot("skids", 28.097, .374, -.44, to=.91, speed=1.26, trim=.218)

    def roof_drop(self):
        # A zipper of cracks follows the seam out from centre. The pieces
        # reach the paving a few frames after the leading edge hits the hat.
        self.spot("roof", 23.927, .36, .156, speed=.938)
        self.spot("split", 24.304, .403, -.13, to=-.74, speed=.88)
        self.spot("split", 24.436, .314, .33, to=.89, speed=1.232)
        self.spot("slab", 24.116, .71, -.68, to=.25, speed=1.333, limit=1.493)
        self.spot("slab", 24.263, .64, .89, to=-.19, speed=1.42, limit=1.513)
        self.spot("impact", 24.893, 1.08, -.059, speed=.923, limit=.492)
        self.spot("avalanche", 24.892, .81, .42, to=-.8, speed=1.027, limit=.534)
        self.spot("impact", 25.091, .75, -.58, speed=.719, limit=.27)
        self.spot("crystals", 25.061, .445, .83, to=-.13, speed=1.49, limit=.54)
        self.spot("crystals", 25.117, .36, -.81, speed=1.219, limit=.39)
        # Pitch the body down under the close sounds. The two overtones
        # carry the weight of the hit on small speakers. Cut to stillness.
        t = seconds(.417)
        f = phase(39.8+47*np.exp(-23*t))
        thud = np.sin(f)+.39*np.sin(2.03*f)+.213*np.sin(3.07*f)
        self.cue(24.989, thud*edge(t,.015,.153)*np.exp(-6.5*t), 0., .396)
        self.mix[round(25.448*RATE):round(25.7*RATE)] = 0.

    def dub(self, locale):
        voice, rate = sf.read(TAKES / f"mallard-{locale}.wav")
        if rate != RATE or voice.shape != (RATE*30,):
            raise ValueError("Expected a complete 30-second 44.1 kHz dialogue stem")
        # Look slightly ahead for the first consonant, then hold through
        # short pauses. Apply gain before adding the foreground transients.
        block = RATE//100
        speech = np.minimum(1., 18*np.mean(voice.reshape((-1, block))**2, axis=1)**.5)
        ducker = ndimage.maximum_filter1d(speech, size=25)
        ducker = ndimage.gaussian_filter1d(ducker, 6)
        ducker = np.interp(np.arange(len(voice))/block, np.arange(len(ducker)), ducker)
        self.mix *= (.85-.31*ducker)[:, None]
        self.score(ducker)
        self.locations()
        for side in [0, 1]:
            # A small reflection off the timber lodge, no long room tail.
            self.mix[:, side] += voice + .042*np.roll(voice, 896 + side*219)

    def render(self, path, closing, locale=None, extended=False):
        self.air()
        self.slide()
        self.sled(28.1,1.90,.146)
        if locale:
            self.sled(8.55,1.954,.059)
            self.sled(16.13,1.723,.045)
            self.dub(locale)
        else:
            self.birds()
            self.music(28.1,'frostpeak-fast.ogg',1.889,1.37,.153)
            for key in [58,62,65,70]:
                self.cue(29.534,instrument('keys',key,.286,.073,self.rng))
            self.tour()
        # Derive the short ending from the same full-length mix. Keep
        # exactly the same gain and dynamics across both exports.
        audio = signoff(self.mix, locale, extended) if locale else self.mix
        audio *= edge(seconds(len(audio)/RATE), .024, .047)[:,None]
        meter = loudness.Meter(RATE)
        audio *= 10**((-16-meter.integrated_loudness(audio))/20)
        audio = .89*np.tanh(audio/.89)
        audio *= 10**((-16-meter.integrated_loudness(audio))/20)
        peak = max(abs(signal.resample_poly(audio,4,1,axis=0)).max(),.001)
        audio *= min(1., .868/peak)
        if closing:
            audio = audio[19*RATE:]
        print(f'{len(audio)/RATE:.1f}s, {meter.integrated_loudness(audio):.1f} LUFS, '
              f'{20*np.log10(min(peak, .868)):.1f} dBTP')
        sf.write(path, audio, RATE, subtype='PCM_24')


if __name__ == '__main__':
    args = argparse.ArgumentParser()
    args.add_argument('out', type=Path)
    args.add_argument('--takeoff', action='store_true')
    args.add_argument('--studio', choices=['en', 'fr-CA'], help='Mix the local voice, swing and foley takes')
    args.add_argument('--extended', action='store_true', help='Leave three seconds for the sung Kilowatt Tycoon hook')
    options = args.parse_args()
    if options.extended and not options.studio:
        args.error('The sung tag requires --studio')
    Soundstage().render(options.out, options.takeoff, options.studio, options.extended)
