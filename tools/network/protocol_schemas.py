"""Check the Rust wire against the independent schemas in the pilot's pinned ocpp.

Fixtures exist only in the build directory. Generate minimal calls and replies
for both action catalogues, then check those and real simulation traffic.
"""
import json
import sys
from functools import cache
from pathlib import Path

import ocpp
from jsonschema import FormatChecker, validators

ROOT = Path(ocpp.__file__).parent
VERSIONS = {"ocpp1.6": "v16", "ocpp2.0.1": "v201"}


@cache
def load(version, action, response):
    suffix = "Response" if response else ("Request" if version == "ocpp2.0.1" else "")
    schema_dir = ROOT / VERSIONS[version] / "schemas"
    path = schema_dir / f"{action}{suffix}.json"
    schema = json.loads(path.read_text())
    return schema, validators.validator_for(schema)(schema, format_checker=FormatChecker())


def example(node, root, full=False):
    if "$ref" in node:
        target = root
        for name in node["$ref"].split("/")[1:]:
            target = target[name]
        return example(target, root, full)
    if "enum" in node:
        return node["enum"][0]
    kind = node.get("type")
    if kind == "object":
        keys = node.get("properties", {}) if full else node.get("required", [])
        return {k: example(node["properties"][k], root, full) for k in keys}
    if kind == "array":
        return [example(node["items"], root, full) for _ in range(max(1, node.get("minItems", 1)))]
    if kind in ("number", "integer"):
        return max(1, node.get("minimum", 1))
    if kind == "boolean":
        return True
    if node.get("format") == "date-time":
        return "2026-01-01T00:00:00Z"
    if node.get("format") == "uri":
        return "https://example.invalid/"
    return "A" * max(1, node.get("minLength", 1))


def actions(version):
    # The Python library also ships 1.6 extensions outside our catalogue.
    # Rust tests check the same table against the compiled directions.
    matrix = Path(__file__).resolve().parents[2] / "spec" / "PROTOCOL_SUPPORT.md"
    label = {"ocpp1.6": "1.6J", "ocpp2.0.1": "2.0.1"}[version]
    return {line.split("|")[2].strip() for line in matrix.read_text().splitlines()
            if line.startswith(("| Both |", f"| {label} |"))}


def prepare(path):
    with path.open("w") as stream:
        for version in VERSIONS:
            for action in sorted(actions(version)):
                for response in (False, True):
                    root, validator = load(version, action, response)
                    for full in (False, True):
                        payload = example(root, root, full)
                        validator.validate(payload)
                        print(json.dumps([version, action, response, payload]), file=stream)


def verify(path):
    covered = {v: set() for v in VERSIONS}
    count = 0
    for line in path.read_text().splitlines():
        version, action, response, payload = json.loads(line)
        _, validator = load(version, action, response)
        error = next(validator.iter_errors(payload), None)
        if error:
            raise ValueError(f"{version} {action} response={response} {error.json_path} {error.message}")
        covered[version].add((action, response))
        count += 1
    for version in VERSIONS:
        expected = actions(version)
        pairs = covered[version]
        both = {a for a, r in pairs if (a, not r) in pairs}
        print(f"{version}: checked requests and responses for {len(both)} actions")
        if both != expected:
            raise ValueError(f"{version} catalogue mismatch: {sorted(both ^ expected)}")
    print(f"Validated {count} wire messages")


if __name__ == "__main__":
    {"prepare": prepare, "verify": verify}[sys.argv[1]](Path(sys.argv[2]))
