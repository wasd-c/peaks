"""Materialize synthetic Electron requests and Python replies for the std-only Rust test."""

import argparse
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parent / "fixtures" / "bridge-contract.json"
OUTPUT = HERE / "bridge-contract.ndjson"


def frames() -> str:
    contract = json.loads(SOURCE.read_text(encoding="utf-8"))
    lines = []
    for case in contract["cases"]:
        request = case["request"]
        response = case["response"]
        if request["id"] != response["id"]:
            raise ValueError(f"{case['name']}: request and reply IDs differ")
        # Match JSON.stringify and peaks.bridge._bridge_response_line respectively.
        lines.append(json.dumps(request, ensure_ascii=False, separators=(",", ":")))
        lines.append(json.dumps(response, ensure_ascii=True))
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify without rewriting the fixture.")
    args = parser.parse_args()
    expected = frames()
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != expected:
            raise SystemExit("Stale NDJSON. Run generate_frames.py without --check.")
    else:
        OUTPUT.write_text(expected, encoding="utf-8", newline="\n")
