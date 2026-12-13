"""Cache one time-aligned take per script, voice and set of recording options."""
import base64
import hashlib
import json
import subprocess


def aligned(takes, locale, actor, request, generate):
    signature = hashlib.sha256(json.dumps(request, sort_keys=True).encode()).hexdigest()[:12]
    takes.mkdir(parents=True, exist_ok=True)
    root = takes / f"{locale}-{signature}"
    path = root.with_suffix(".json")
    if not path.is_file():
        if not generate:
            raise SystemExit(f"Missing cached {locale} take, pass --generate to create it")
        print(f"Recording {locale} with {actor}, {len(request['text'])} characters", flush=True)
        args = ["elevenlabs", "text-to-speech", "convert_with_timestamps", "--retries", "0",
                "--output-format", "mp3_44100_128", "--format", "json"]
        for key, value in request.items():
            args.extend(["--" + key.replace("_", "-"), value if isinstance(value, str) else json.dumps(value)])
        result = subprocess.run(args, stdout=subprocess.PIPE)
        if result.returncode:
            error = json.loads(result.stdout or b"{}").get("error", {})
            raise SystemExit(str(error)[:720])
        payload = json.loads(result.stdout)
        if not payload.get("alignment") or not payload.get("audio_base64"):
            raise ValueError(f"Incomplete {locale} take")
        path.write_bytes(result.stdout)
    payload = json.loads(path.read_bytes())
    alignment = payload["alignment"]
    if not alignment or not payload["audio_base64"]:
        raise ValueError(f"No dialogue or timestamps in {path}")
    root.with_suffix(".mp3").write_bytes(base64.b64decode(payload["audio_base64"], validate=True))
    print(f"{locale}: {root.name}, {alignment['character_end_times_seconds'][-1]:.3f}s", flush=True)
    return root, alignment
