#!/usr/bin/env python3
"""Record a command verbatim, its exit code, duration, and complete output."""
import argparse
import datetime
import json
import pathlib
import subprocess
import time

parser = argparse.ArgumentParser()
parser.add_argument("name")
parser.add_argument("command", nargs=argparse.REMAINDER)
args = parser.parse_args()
root = pathlib.Path(__file__).resolve().parents[3]
evidence = root / "docs/migration/evidence/p0"
evidence.mkdir(parents=True, exist_ok=True)
start = time.monotonic()
with (evidence / f"{args.name}.log").open("w") as output:
    result = subprocess.run(args.command, cwd=root, stdout=output, stderr=subprocess.STDOUT)
record = {"command": args.command, "exit": result.returncode,
          "seconds": round(time.monotonic() - start, 3),
          "ended_utc": datetime.datetime.now(datetime.timezone.utc).isoformat()}
(evidence / f"{args.name}.result.json").write_text(json.dumps(record, indent=2) + "\n")
raise SystemExit(result.returncode)
