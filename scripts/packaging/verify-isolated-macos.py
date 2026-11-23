#!/usr/bin/env python3
"""Bounded ZIP-layout + daemon CLI regression; NEVER Finder/GUI/old-release acceptance.

No system service commands. Only a fresh temporary HOME/prefix, loopback endpoints,
per-run secret and the exact child process are used. Original candidate is read-only.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import secrets
import shutil
import socket
import subprocess
import tempfile
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--candidate', required=True, type=Path, help='directory containing Weather.app and Weather.app.zip')
parser.add_argument('--evidence', required=True, type=Path)
args = parser.parse_args()
candidate = args.candidate.resolve(strict=True)
evidence = args.evidence.resolve()
evidence.mkdir(parents=True, exist_ok=True)
report = {'scope': 'filesystem-only install/reinstall/remove and isolated daemon CLI; no GUI or old-version rollback', 'commands': []}


def digest(path):
    h = hashlib.sha256()
    with open(path, 'rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


with tempfile.TemporaryDirectory(prefix='weather-p6a-') as temporary:
    sandbox = Path(temporary)
    home = sandbox / 'home'
    home.mkdir()
    config_dir = home / '.weather' / 'config'
    config_dir.mkdir(parents=True)
    config = config_dir / 'weather.toml'
    env = {'PATH': '/usr/bin:/bin:/usr/sbin:/sbin', 'HOME': str(home),
           'USERPROFILE': str(home), 'TMPDIR': str(sandbox),
           'XDG_CONFIG_HOME': str(home / 'config'), 'XDG_CACHE_HOME': str(home / 'cache'),
           'XDG_DATA_HOME': str(home / 'data'), 'WEATHER_CONFIG': str(config),
           'WEATHER_GUI_CONFIG': str(config_dir / 'weather-gui.toml'),
           'WEATHER_GUI_DB': str(home / 'cache' / 'weather-gui.db')}
    # Retain reservations until immediately before starting our process. HMAC and
    # exact config-path assertions guard against touching another listener.
    reservations = [socket.socket() for _ in range(2)]
    for reservation in reservations:
        reservation.bind(('127.0.0.1', 0))
    ports = [s.getsockname()[1] for s in reservations]
    config.write_text(f'''config_version = 2
stations = []
[engine]
request_timeout_ms = 300
startup_timeout_ms = 3000
lock_path = "{sandbox}/engine.lock"
log_level = "error"
[ipc]
rpc_endpoint = "tcp://127.0.0.1:{ports[0]}"
pub_endpoint = "tcp://127.0.0.1:{ports[1]}"
hmac = "hmac_key"
hmac_key = "{secrets.token_hex(16)}"
hmac_env_key_name = ""
[db]
path = "{sandbox}/weather.db"
timezone = "UTC"
[updater]
weather_ttl_seconds = 600
province_ttl_seconds = 86400
default_provider = "nmc"
[[updater.provider]]
name = "nmc"
base_url = "http://127.0.0.1:9"
request_timeout_seconds = 1
''')
    original_config = digest(config)

    def run(command, expected=0, timeout=12):
        result = subprocess.run([str(v) for v in command], cwd=sandbox, env=env,
                                capture_output=True, text=True, timeout=timeout)
        entry = {'command': [str(v) for v in command], 'exit': result.returncode,
                 'stdout': result.stdout, 'stderr': result.stderr}
        report['commands'].append(entry)
        (evidence / 'isolated-result.json').write_text(json.dumps(report, indent=2))
        if result.returncode != expected:
            raise RuntimeError(json.dumps(entry))
        return result.stdout

    prefix = sandbox / 'Applications'
    prefix.mkdir()
    run(['/usr/bin/ditto', '-x', '-k', candidate / 'Weather.app.zip', prefix])
    app = prefix / 'Weather.app'
    binary = app / 'Contents' / 'MacOS' / 'weather.app'
    assert digest(binary) == digest(candidate / 'Weather.app' / 'Contents' / 'MacOS' / 'weather.app')
    info = plistlib.loads((app / 'Contents' / 'Info.plist').read_bytes())
    assert info['CFBundleIdentifier'] == 'dev.weather.desktop'
    run(['/usr/bin/codesign', '--verify', '--deep', '--strict', app])
    assert '0.1.4' in run([binary, 'daemon', '--version'])
    run([binary, 'tui', '--help'])
    rejected = run([binary, 'gui', '--renderer', 'tauri'], expected=1)
    run([binary, 'daemon', 'service', 'install', 'systemd', '--no-modification-service', '--path', sandbox / 'service'], expected=1)
    assert not (sandbox / 'service').exists()
    for reservation in reservations:
        reservation.close()
    daemon_log = open(evidence / 'isolated-daemon.log', 'wb')
    process = subprocess.Popen([str(binary), 'daemon', 'run', '--foreground', '--config', str(config)],
                               cwd=sandbox, env=env, stdout=daemon_log, stderr=subprocess.STDOUT)
    report['daemon_pid'] = process.pid
    try:
        ready = None
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            assert process.poll() is None, 'daemon exited before ready'
            status = json.loads(run([binary, 'daemon', 'probe', '--config', config, '--verbose']))
            if status['state'] == 'running':
                ready = status
                break
            time.sleep(0.1)
        assert ready is not None, 'isolated daemon did not become ready'
        assert ready['config_path'] == str(config)
        assert ready['rpc_endpoint'] == f'tcp://127.0.0.1:{ports[0]}'
        run([binary, 'daemon', 'stop', '--config', config], timeout=16)
        assert process.wait(timeout=5) == 0
    finally:
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=4)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        daemon_log.close()
        report['daemon_exit'] = process.returncode
    database_hash = digest(sandbox / 'weather.db')
    # Same candidate reinstallation only: this is NOT a cross-version upgrade.
    shutil.rmtree(app)
    run(['/usr/bin/ditto', '-x', '-k', candidate / 'Weather.app.zip', prefix])
    assert digest(binary) == digest(candidate / 'Weather.app' / 'Contents' / 'MacOS' / 'weather.app')
    assert digest(config) == original_config
    assert digest(sandbox / 'weather.db') == database_hash
    shutil.rmtree(app)
    assert digest(config) == original_config
    assert digest(sandbox / 'weather.db') == database_hash
    report.update(result='PASS within stated narrow scope', config_preserved=True,
                  database_preserved=True, temp_install_removed=True,
                  gui='NOT_RUN', old_version_upgrade_rollback='NOT_RUN: no provenance-verified old artifact',
                  owned_shared_gui_lifecycle='NOT_RUN', child_remaining=False)
(evidence / 'isolated-result.json').write_text(json.dumps(report, indent=2))
print(json.dumps({key: value for key, value in report.items() if key != 'commands'}, indent=2))
