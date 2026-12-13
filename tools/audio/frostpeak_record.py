"""Record The Off-Season dialogue and soundtrack. Only --generate calls ElevenLabs."""
import argparse
import shutil
from pathlib import Path

from voice_take import aligned

ROOT = Path(__file__).resolve().parents[2]
TAKES = ROOT / ".local-audio/frostpeak"
CUES = ROOT / "v2/live/frostpeak/takeoff"
# The same Chris performance as the marina pitch, in both languages.
CHRIS = "iP95p4xoKVk53GoZ742B"
ARCHIVE = {
    "theme": "service-shift/takes/jingle.mp3",
    "offer-en": "breakwater/free/takes/play.mp3",
    "offer-fr-CA": "breakwater/fr-CA/takes/cta.mp3",
}
PITCH = {
    "en": [
        "[warm, conversational] People kept asking me what I do when the marina freezes over.",
        "[proudly] Diversify!",
        "[wryly] Turns out people will drive three hours to experience the weather I spent my entire life flying away from.",
        "[selling, upbeat] Charge your car, charge your sled, spend the whole day on the mountain!",
        "[quietly, deadpan] Next year, I’m diversifying somewhere warmer.",
    ],
    "fr-CA": [
        "[natural Québécois French accent] [warm, conversational] Le monde me demande ce que je fais quand la marina gèle.",
        "[proudly] Je me diversifie!",
        "[wryly] Le monde fait trois heures de char pour venir geler ici. Moi, j’ai passé ma vie à voler vers le sud pour éviter ça.",
        "[selling, upbeat] Branchez votre auto, branchez votre motoneige, pis passez la journée sur les pistes!",
        "[quietly, deadpan] L’an prochain, je me diversifie au chaud.",
    ],
}


PICKUPS = {
    "en": [
        "[welcoming, proud] Charge your car!",
        "[playfully] Charge your sled!",
        "[triumphantly] Spend the whole day on the mountain!",
    ],
    "fr-CA": [
        "[natural Québécois French accent] [storytelling] Le monde me demande… [confiding] ce que je fais quand la marina gèle.",
        "[welcoming, proud] Branchez votre auto!",
        "[playfully] Branchez votre motoneige!",
        "[triumphantly] Pis passez la journée sur les pistes!",
    ],
}


def take(locale, generate=False, *, pickup=False):
    name = "pickup-" + locale if pickup else locale
    return aligned(TAKES, name, "Chris", {
        "voice_id": CHRIS,
        "text": "\n\n".join((PICKUPS if pickup else PITCH)[locale]),
        "language_code": locale[:2],
        "model_id": "eleven_v4",
        "voice_settings": {"stability": 0.5},
    }, generate)


SCORE = (
    "Original instrumental swing for a warm, witty 1950s winter travel film. "
    "A tiny live jazz combo on an intimate stereo soundstage. Exactly 128 BPM in 4/4, "
    "B flat major. Begin immediately on a strong downbeat with a playful two-note "
    "brass pickup, then settle into walking acoustic upright bass and brushed snare, "
    "light piano comping, soft bouncing sleigh bells. Little answering syncopated "
    "figures on plunger-muted trumpet and trombone, lots of room for the voiceover. "
    "Bright, dapper, a little swagger, no big solos. Eight buoyant bars, then a "
    "quick triumphant brass button ending on a tight big-band chord with a short "
    "natural ring out. No intro, no singing or voices, no sound effects."
)
FOLEY = {
    "split": (1.1, "A single close, very tactile crack of a thick icy crust of snow "
              "splitting under tension. A brittle fast zipper of tiny fractures, very dry."),
    "avalanche": (2.9, "A massive wall of snow tumbles right over the microphone. "
                  "Deep low rumbling snow slide, an accelerating rushing wave of fine "
                  "powder and granular ice, immediate and enveloping. No wind or voices."),
    "impact": (1.65, "A massive slab of packed wet snow drops from a tall roof into "
               "deep snow right beside the microphone. A single sudden deep bassy "
               "body slam with a crunchy texture and a very short muffled decay. "
               "No explosion or reverberation."),
    "crystals": (1.25, "A brief scattering of tiny ice crystals pattering against the lens "
                 "of a camera. Crisp high, dry, close little ticks dying away."),
    "calls": (2.5, "Two clear raspy wild mallard duck quacks in flight with a short gap between. "
              "Natural airy outdoor field recording with no other birds."),
    "flock": (3.4, "Pass very close beneath a small flock of wild ducks in rapid flight, "
              "overlapping flutter and buffeting of real feathered wings, then gone. No bird calls."),
    "roof": (1.35, "A single small dry wooden roof joint taking a heavy load. "
             "Quiet fibrous wood creak and a tiny sharp wooden tick at the end."),
    "slab": (2.0, "A thick sheet of powder snow slides off a sloped roof, a granular hiss "
             "then a heavy soft muffled whump into deep fluffy snow. Brief patter of crumbs."),
    "boots": (3.0, "Ski boots walking briskly over freshly packed dry squeaky snow. "
              "Several crisp, distinct, weighty steps at an even tempo."),
    "coupler": (1.15, "Close-up, a chunky electric car charging handle seats in a socket, "
                "smooth plastic sliding home then a very distinct mechanical spring latch click."),
    "skids": (3.3, "A pair of snowmobile skis on crusty snow. A fast approaching shushing skid, "
              "a very close whoosh with a spray of snow and gravelly ice, receding. No motor."),
    "turn": (1.55, "A snowboard lands firmly in powder and carves hard to one side. "
             "A weighty low board slap followed by a rushing wide spray of icy powder."),
}


def studio(name, generate):
    from elevenlabs import compose, generate as sound
    path = TAKES / f"{name}.mp3"
    if path.is_file():
        return path
    if not generate:
        raise SystemExit(f"Missing {name}, use --generate to record it")
    TAKES.mkdir(parents=True, exist_ok=True)
    if name == "band":
        compose(name, path, 18, SCORE)
    else:
        length, prompt = FOLEY[name]
        sound(name, path, length, [
            "text-to-sound-effects", "convert", "--model-id", "eleven_text_to_sound_v3",
            "--duration-seconds", str(length), "--text",
            f"{prompt} Clean isolated film foley on silent background. No music or voices.",
        ])
    return path


def import_campaign(projects):
    """Reuse the recorded Brian sign-offs and the original sung hook."""
    TAKES.mkdir(parents=True, exist_ok=True)
    for name, source in ARCHIVE.items():
        dest = TAKES / (name + ".mp3")
        if not dest.is_file():
            if not (projects / source).is_file():
                raise SystemExit(f"Missing {source}, pass --projects with the campaign projects directory")
            shutil.copyfile(projects / source, dest)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("takes", nargs="+", choices=[*PITCH, "band", "foley", "campaign", *FOLEY])
    parser.add_argument("--projects", type=Path, default=ROOT.parent / "kilowatt-tycoon-video/projects")
    parser.add_argument("--generate", action="store_true", help="Spend credits only on missing takes")
    args = parser.parse_args()
    for name in args.takes:
        if name == "campaign":
            import_campaign(args.projects)
        elif name in PITCH:
            take(name, args.generate)
            take(name, args.generate, pickup=True)
        else:
            for effect in FOLEY if name == "foley" else [name]:
                studio(effect, args.generate)
