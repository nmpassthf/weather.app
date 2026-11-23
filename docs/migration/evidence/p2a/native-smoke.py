#!/usr/bin/env python3
"""Opt-in macOS native smoke, with independent HOME/config/cache/lock/endpoints.
Runs the real provider through the real owned daemon; never injects a fixture.
SIGTERM requests the renderer's normal Closing -> shutdown_owned -> Closed path.
No accessibility, screenshot, private desktop, or pre-existing daemon operations.
"""
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import tempfile
import sys
import time

repo = Path(__file__).resolve().parents[4]
binary = repo / "target/debug/weather-app"
root = Path(tempfile.mkdtemp(prefix="weather-gpui-launcher-native-"))
ports = []
for _ in range(2):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        ports.append(sock.getsockname()[1])
config = root / "weather.toml"
config.write_text('''config_version = 2
[engine]
request_timeout_ms = 3000
startup_timeout_ms = 8000
lock_path = "engine.lock"
log_level = "info"
[ipc]
rpc_endpoint = "tcp://127.0.0.1:%d"
pub_endpoint = "tcp://127.0.0.1:%d"
hmac = "disabled"
hmac_key = "weather-dev-default-key"
hmac_env_key_name = ""
[db]
path = "weather.db"
timezone = "Asia/Shanghai"
[updater]
weather_ttl_seconds = 600
province_ttl_seconds = 86400
default_provider = "nmc"
[[updater.provider]]
name = "nmc"
base_url = "https://www.nmc.cn"
request_timeout_seconds = 20
[[stations]]
name = "北京-北京市"
enabled = true
''' % tuple(ports))
env = {key: value for key, value in os.environ.items() if not key.startswith("WEATHER_")}
env.update(HOME=str(root), XDG_CACHE_HOME=str(root / "cache"),
           WEATHER_CONFIG=str(config), WEATHER_GUI_CONFIG=str(root / "gui.toml"),
           WEATHER_GUI_DB=str(root / "gui.db"))
log = root / "native.log"
with log.open("w") as output:
    process = subprocess.Popen([str(binary), "gui", "--renderer", "gpui"], cwd=root, env=env, stdout=output, stderr=subprocess.STDOUT)
    deadline = time.monotonic() + 90
    while time.monotonic() < deadline and process.poll() is None:
        if "weather-gpui: preview station=" in log.read_text():
            break
        time.sleep(0.25)
    native_termination = None
    if process.poll() is None and "--native-quit" in sys.argv:
        native = subprocess.run(["/usr/bin/swift", "-module-cache-path", str(root / "swift-cache"), "-e",
            'import AppKit; let app = NSRunningApplication(processIdentifier: Int32(CommandLine.arguments[1])!); print(app?.terminate() as Any)',
            str(process.pid)], capture_output=True, text=True, timeout=90)
        native_termination = dict(exit_code=native.returncode, output=native.stdout, error=native.stderr)
    elif process.poll() is None:
        process.send_signal(signal.SIGTERM)
    try:
        code = process.wait(timeout=30)
    except subprocess.TimeoutExpired:
        code = None
text = log.read_text()
probe = subprocess.run([str(binary), "daemon", "probe", "--config", str(config)], cwd=root, env=env, capture_output=True, text=True, timeout=15)
summary = dict(root=str(root), pid=process.pid, exit_code=code, native_termination=native_termination,
               native_opened="native window opened" in text,
               preview_reply="preview station=" in text,
               real_temperature="temperature=Some(" in text,
               provider_success="outcome=success" in text,
               closing="weather-gpui: Closing" in text,
               closed="weather-gpui: Closed" in text,
               probe_exit=probe.returncode, probe_output=probe.stdout, probe_error=probe.stderr)
print(json.dumps(summary, ensure_ascii=False, indent=2))
print("--- application-only log ---")
print(text[-16000:])
raise SystemExit(0 if code == 0 and summary["native_opened"] and summary["real_temperature"] and summary["provider_success"] and summary["closing"] and summary["closed"] and probe.stdout.strip() == "not_running" else 1)
