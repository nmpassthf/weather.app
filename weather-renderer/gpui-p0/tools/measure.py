#!/usr/bin/env python3
"""20 warm-process probe runs. Proxy milestones are not presentation/input latency.

Never purges OS caches. Does not run the installed Weather app or use its files.
"""
import hashlib
import json
import os
import pathlib
import statistics
import subprocess
import threading
import time

root = pathlib.Path(__file__).resolve().parents[3]
evidence = root / "docs/migration/evidence/p0"
binary = root / "weather-renderer/gpui-p0/target/debug/weather-gpui-p0"
rows = []
for index in range(20):
    started = time.monotonic()
    proc = subprocess.Popen([str(binary)], cwd="/tmp", env={**os.environ, "WEATHER_P0_QUIT_AFTER_MS": "1500"},
                            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    row = {"iteration": index + 1, "cache_state": "warm-process; OS filesystem/shader caches uncontrolled", "events": [], "samples": []}
    def read_events():
        for line in proc.stderr:
            try:
                row["events"].append({"observed_ms": (time.monotonic() - started) * 1000, **json.loads(line)})
            except json.JSONDecodeError:
                row.setdefault("stderr", []).append(line.rstrip())
    reader = threading.Thread(target=read_events)
    reader.start()
    while proc.poll() is None:
        sample = subprocess.run(["ps", "-p", str(proc.pid), "-o", "rss=,%cpu="], capture_output=True, text=True)
        fields = sample.stdout.split()
        if len(fields) == 2:
            row["samples"].append({"observed_ms": (time.monotonic() - started) * 1000,
                                   "rss_kib": int(fields[0]), "ps_cpu_percent_lifetime": float(fields[1])})
        if time.monotonic() - started > 15:
            proc.terminate()
            row["timeout"] = True
        time.sleep(0.2)
    reader.join()
    row["exit"] = proc.returncode
    row["process_duration_ms"] = (time.monotonic() - started) * 1000
    rows.append(row)
    (evidence / "probe-warm-raw.json").write_text(json.dumps(rows, ensure_ascii=False, indent=2) + "\n")
    print(f"{index + 1}/20 exit={proc.returncode}", flush=True)

summary = {"runs": len(rows), "profile": "dev unoptimized + debuginfo", "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
           "fixture_sha256": hashlib.sha256((root / "weather-renderer/gpui-p0/fixtures/scenarios.json").read_bytes()).hexdigest(),
           "scope": "GPUI P0 probe only; no cross-renderer comparison; 20 warm-process runs, not controlled cold starts",
           "notes": ["first-paint-submitted is CPU paint callback, not GPU presentation", "window-opened is creation, not verified operability", "Tokio reply is a synthetic 100ms timer, not engine data/cache completion", "ps %cpu is a lifetime average, not an interval utilization", "0.2s polling bounds observed exit latency", "No GPU counters, frame times, scrolling/zoom workloads, cold runs, or legacy equivalent fixture harness are measured"]}
for name in ["first-paint-submitted", "window-opened", "runtime-reply"]:
    values = [e["observed_ms"] for r in rows for e in r["events"] if e.get("event") == name]
    summary[name] = {"n": len(values), "median_observed_ms": statistics.median(values)} if values else {"n": 0}
shutdown = []
exits = []
idle = []
for row in rows:
    events = {e["event"]: e for e in row["events"]}
    if "runtime-shutdown-end" in events and "runtime-shutdown-begin" in events:
        shutdown.append(events["runtime-shutdown-end"]["elapsed_ms"] - events["runtime-shutdown-begin"]["elapsed_ms"])
    if "quit-request" in events:
        exits.append(row["process_duration_ms"] - events["quit-request"]["observed_ms"])
    if "runtime-reply" in events:
        idle.extend(s["rss_kib"] for s in row["samples"] if s["observed_ms"] > events["runtime-reply"]["observed_ms"] + 200)
summary["runtime_shutdown_ms"] = {"n": len(shutdown), "median": statistics.median(shutdown), "max": max(shutdown)} if shutdown else {"n": 0}
summary["quit_to_observed_exit_ms"] = {"n": len(exits), "median": statistics.median(exits)} if exits else {"n": 0}
summary["idle_rss_kib"] = {"n": len(idle), "median": statistics.median(idle)} if idle else {"n": 0}
summary["all_exit_zero"] = all(r["exit"] == 0 for r in rows)
(evidence / "probe-warm-summary.json").write_text(json.dumps(summary, indent=2) + "\n")
if not summary["all_exit_zero"] or summary["runtime_shutdown_ms"]["n"] != 20:
    raise SystemExit("Not all runs exited cleanly with cleanup evidence")
