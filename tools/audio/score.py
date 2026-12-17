"""Original instrumental cues for Kilowatt Tycoon. Generation is always opt-in."""

import argparse

from elevenlabs import LOCAL, TAKES, compose
from mix import music_loop

# Seconds, requested tempo and musical direction. Each station has its own
# rhythm section and an alternate performance for time acceleration.
CUES = {
    "ignition": (
        45, 100,
        "An optimistic game title for a city waking up. D major. Start immediately "
        "with an intimate felt piano answering a tiny rising glass arpeggio, "
        "D F-sharp A E. A soft relay-like wood knock finds the pocket with "
        "a ticking brushed kit, round analog pulse bass and pizzicato strings. "
        "In bar five, open up a beautiful wide chord of parallel airy synths. "
        "Curiosity and anticipation, like the lights coming on block by block. "
        "Let the original little motif return on a different instrument."
    ),
    "dispatch": (
        64, 104,
        "A bright company selection screen in D major. An airy clavinet skipping "
        "over a tight bouncing pizzicato double bass, tiny finger snaps, felted "
        "mallets and softly brushed cymbals. Alternate clean jazz guitar harmonics "
        "and a toy-sized analog pluck on the D F-sharp A E motif. Witty, tactile, "
        "confident, lots of negative space. A lift with a warm string quartet "
        "after sixteen bars then back to the small ensemble."
    ),
    "bench": (
        74, 88,
        "A meticulous repair puzzle in E Dorian. Minimal downtempo electronica. "
        "Soft rubbery modular bass sequence, little interlocking ticks and brushed "
        "metallic rim work, short muted piano dyads and a distant glass pulse. "
        "Small variations in the filter on the eighth notes. A craftsman quietly "
        "finding the fault, calm concentration, a thread of tension. No alarms."
    ),
    "first-street": (
        94, 96,
        "Golden autumn in a little downtown square, G major. A small live "
        "soul-jazz ensemble. Lazy behind-the-beat snare with ghost notes, "
        "fingerstyle bass and Wurlitzer piano, short clean guitar replies. "
        "A gently mischievous vibraphone sings the hook. A new countermelody "
        "in a pair of velvet muted horns for eight bars, then leave more space. "
        "Feels like a favourite corner bakery opening up on a Saturday."
    ),
    "first-street-fast": (
        77, 116,
        "Rush hour at a leafy town square. G major. Nimble live soul-funk, "
        "Wurlitzer, syncopated choppy guitar, tight bass with ghost notes, "
        "backbeat, tambourine, a vibraphone and two muted horns trading "
        "little two-bar replies. Bright and propulsive without a hard edge."
    ),
    "express": (
        86, 104,
        "Neon reflected on a river outside an art deco cinema. A major city "
        "pop and cinematic synth funk. Shimmering chorus guitar, plump octave "
        "bass, satin electric keys, gated pocket snare and a wide analog pad. "
        "A rubbery mono synth picks out a wistful hook. Shift the lead to "
        "double-tracked guitar for the second pass, vintage convertible sunset."
    ),
    "express-fast": (
        72, 124,
        "Bright marquees flick past on a riverside boulevard at night. A major. "
        "Glossy nu disco with a dancing octave bass, clipped chorus guitar "
        "sixteenths, small string stabs and sweeping analog brass. A glassy "
        "poly synth answers the bass every four bars. Motorway momentum, "
        "clean filtered hats and an elegant four-on-the-floor kick."
    ),
    "fleet": (
        88, 102,
        "A massive freight terminal under the Phoenix sun. Tight left-field "
        "desert electro in F-sharp minor. Syncopated drum machine, dry metallic "
        "clacks, clipped sequenced bass ostinato and spacious tremolo electric "
        "guitar with occasional slide bends out on the horizon. Two low analog "
        "horn notes answer. Hefty mechanical swing, precision and heat haze."
    ),
    "fleet-fast": (
        72, 126,
        "A fleet rolling out of a desert distribution yard. F-sharp minor. "
        "Detroit electro, lean broken beat, pneumatic-sounding snare, chain of "
        "short metallic hats and a muscular interlocked octaving synth bass. "
        "Short surf-twang guitar slides and low synth brass echo across the "
        "stereo field. A relentlessly precise, playful conveyor rhythm."
    ),
    "alley": (
        81, 112,
        "A lively scooter district in Ho Chi Minh City. Modern Vietnamese "
        "indie groove in D major. Bright đàn tranh zither plucks and bends "
        "trading short phrases with a palm-muted electric guitar. An expressive "
        "đàn bầu monochord slides into a few held notes. Warm bouncy bass, "
        "wooden phách clicks and a skippy hip-hop kit. Busy, colourful and "
        "light on its feet, like an afternoon weaving between café tables."
    ),
    "alley-fast": (
        69, 134,
        "Evening scooter tap dance through Ho Chi Minh City. D major. Elastic "
        "Vietnamese electro-funk with a nimble two-step garage beat, rounded "
        "syncopated sub, bamboo clappers, clean muted funk guitar and sparkly "
        "đàn tranh zither patterns. Expressive soft bending đàn bầu notes in "
        "the gaps. Playful, urban, precise stop-start syncopation over a "
        "continuous quick shuffle, never frantic."
    ),
    "marina": (
        98, 90,
        "Kingston marina in a warm lake breeze, B-flat major. Laid-back "
        "yacht soul with a gently swaying pocket. Fingerpicked nylon guitar "
        "over Fender Rhodes ninths, shakers, cross-stick and a singing fretless "
        "bass. A breathy muted flugelhorn answers the melody once in a while. "
        "Let the chords shimmer like the water and the drummer ghost the snare. "
        "Expansive but intimate, no cheesy tropical clichés."
    ),
    "marina-fast": (
        80, 112,
        "Speedboats peeling away into bright sun. B-flat major. Breezy West "
        "Coast jazz fusion with a rolling finger bass, sixteenth-note shakers, "
        "skipping hi-hat and crisp live kit. Clean chorused guitar, airy electric "
        "piano and a small flugelhorn section trading a buoyant little refrain. "
        "A quick cut through the water, a distinctly relaxed human swing."
    ),
    "dirtworks": (
        92, 98,
        "A gigantic electric rock quarry, D minor with a Dorian lift. Gritty "
        "cinematic industrial rock. Low baritone electric guitar playing a "
        "distinctive syncopated muted riff, gritty electric bass in unison, "
        "weighty dry floor toms, steel rim hits, a pulsing analog motor and "
        "short low cello ostinatos. Space between the accents, a sly strut. "
        "A widescreen brass answer every eighth bar, heroic and a little unruly."
    ),
    "dirtworks-fast": (
        74, 122,
        "Haul trucks at full tilt in an electric quarry. D Dorian. Driving "
        "industrial breakbeat rock, swung filtered drum breaks layered with "
        "big live floor toms, clanging percussion, punchy fuzz bass and a "
        "tight stop-and-go baritone guitar riff. A low string ostinato and "
        "a swaggering brass answer every eight bars. Kinetic precision and "
        "mischief, no metal shredding or trailer impacts."
    ),
}

PALETTE = (
    "Original premium instrumental management-game score, 4/4. "
    "Immaculate warm studio production, dimensional stereo, tuneful bass "
    "and a playful four-note rising broken ninth as a recurring detail. "
    "Human pocket and understated hooks. Keep room for UI sounds and machinery. "
    "No voice, singing, spoken words, crowd or literal sound effects. "
    "A steady repeating eight-bar harmony, with subtle orchestration changes "
    "and space between phrases. Start on the downbeat with a clear musical identity. "
    "Hold the groove right through the last beat. No intro build, drops, "
    "stops, big fills, final chord or fade. "
)


# First bar (zero based) and length, measured on the selected recordings.
# Recheck the downbeats and tempo of any replacement before installing it.
EDITS = {
    "ignition": (0, 16),
    "dispatch": (8, 16),
    "bench": (0, 24),
    "first-street": (8, 24),
    "first-street-fast": (0, 32),
    "express": (1, 32),
    "express-fast": (8, 24),
    "fleet": (8, 24),
    "fleet-fast": (8, 24),
    "alley": (2, 28),
    "alley-fast": (12, 24),
    "marina": (2, 28),
    "marina-fast": (2, 32),
    "dirtworks": (0, 32),
    "dirtworks-fast": (1, 32),
}
MEASURED_BPM = {"first-street": 95}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generate", action="store_true", help="Spend credits on missing takes")
    parser.add_argument("names", choices=[*CUES, "all"], nargs="+")
    options = parser.parse_args()
    output = LOCAL / "score"
    output.mkdir(parents=True, exist_ok=True)
    for name in CUES if "all" in options.names else options.names:
        seconds, bpm, direction = CUES[name]
        source = TAKES / f"{name}.mp3"
        if not source.exists():
            if not options.generate:
                parser.error(f"Missing {source}. Use --generate to request this cue.")
            TAKES.mkdir(parents=True, exist_ok=True)
            compose(name, source, seconds, f"{bpm} BPM. {PALETTE}{direction}")
        music_loop(source, output / f"{name}.ogg", MEASURED_BPM.get(name, bpm), cut=EDITS[name])


if __name__ == "__main__":
    main()
