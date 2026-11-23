#!/usr/bin/env python3
"""Real source-revision old/new/old CLI+SQLite compatibility, never GUI acceptance.

Requires two independently built, clean immutable Git source trees. Distinct binary
hashes and revisions are mandatory even when both packages declare 0.1.4. No service
commands, GUI launches, system installation, external provider or real HOME access.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import time


def digest(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def source_revision(path):
    def git(*args):
        return subprocess.check_output(['git', '-C', str(path), *args], text=True).strip()
    revision = git('rev-parse', 'HEAD')
    assert not git('status', '--porcelain=v1', '--untracked-files=all'), 'source must be clean'
    assert (path / '.git').is_dir() and not (path / '.git').is_symlink()
    assert not (path / '.git/objects/info/alternates').exists()
    return revision


def verify(args):
    old = args.old_binary.resolve(strict=True)
    candidate = args.new_candidate.resolve(strict=True)
    new = candidate / 'Weather.app/Contents/MacOS/weather.app'
    revisions = [source_revision(args.old_source.resolve(strict=True)),
                 source_revision(args.new_source.resolve(strict=True))]
    assert revisions[0] != revisions[1], 'same-source reinstall is not a cross-version test'
    hashes = [digest(old), digest(new)]
    assert hashes[0] != hashes[1], 'same-binary reinstall is not a cross-version test'
    evidence = args.evidence.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    report = {'scope': 'distinct source revision old/new/old CLI/schema/cache compatibility only',
              'revisions': revisions, 'binary_sha256': hashes, 'commands': [], 'phases': [],
              'gui_finder_ime': 'NOT_RUN: locked session; no GUI launch attempted',
              'gui_cache_read': 'NOT_RUN: GUI not launched',
              'system_service_migration': 'NOT_RUN: prohibited by isolated scope',
              'semver_note': 'Both packages are 0.1.4; revisions and binary hashes differ.'}

    def save():
        (evidence / 'cross-version-result.json').write_text(json.dumps(report, indent=2) + '\n')

    try:
        with tempfile.TemporaryDirectory(prefix='weather-p6b-isolated-') as temporary:
            sandbox = Path(temporary)
            home = sandbox / 'home'
            config_dir = home / '.weather/config'
            config_dir.mkdir(parents=True)
            config = config_dir / 'weather.toml'
            database = home / 'cache/weather.db'
            database.parent.mkdir()
            sidecar = config_dir / 'weather-gui-ui.toml'
            sidecar.write_text('preferences_version = 1\ntheme = "dark"\n# unknown-to-old sidecar sentinel\n')
            env = {'PATH': '/usr/bin:/bin:/usr/sbin:/sbin', 'HOME': str(home),
                   'USERPROFILE': str(home), 'TMPDIR': str(sandbox),
                   'XDG_CONFIG_HOME': str(home / 'config'), 'XDG_CACHE_HOME': str(home / 'cache'),
                   'XDG_DATA_HOME': str(home / 'data'), 'WEATHER_CONFIG': str(config),
                   'WEATHER_GUI_CONFIG': str(config_dir / 'weather-gui.toml'),
                   'WEATHER_GUI_DB': str(home / 'cache/weather-gui.db')}
            reservations = [socket.socket(), socket.socket()]
            for reservation in reservations:
                reservation.bind(('127.0.0.1', 0))
            ports = [s.getsockname()[1] for s in reservations]
            key = secrets.token_hex(16)
            config.write_text(f'''config_version = 2
stations = [{{ name = "P6bProvince-P6bCity", enabled = false }}]
[engine]
request_timeout_ms = 500
startup_timeout_ms = 5000
lock_path = "{sandbox}/engine.lock"
log_level = "error"
[ipc]
rpc_endpoint = "tcp://127.0.0.1:{ports[0]}"
pub_endpoint = "tcp://127.0.0.1:{ports[1]}"
hmac = "hmac_key"
hmac_key = "{key}"
hmac_env_key_name = ""
[db]
path = "{database}"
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
            original_sidecar = digest(sidecar)
            prefix = sandbox / 'Applications'
            prefix.mkdir()
            installed = prefix / 'weather.app'
            owned = []

            def run(command, expected=0, timeout=15):
                command = [str(value) for value in command]
                result = subprocess.run(command, cwd=sandbox, env=env, capture_output=True,
                                        text=True, timeout=timeout)
                # HMAC is ephemeral; do not publish it into committed evidence.
                entry = {'command': [s.replace(key, '<private-hmac>') for s in command],
                         'expected_exit': expected, 'exit': result.returncode,
                         'stdout': result.stdout.replace(key, '<private-hmac>'),
                         'stderr': result.stderr.replace(key, '<private-hmac>')}
                report['commands'].append(entry)
                save()
                assert result.returncode == expected, entry
                return result.stdout

            def snapshot():
                with sqlite3.connect(database) as db:
                    return {table: db.execute('SELECT * FROM ' + table + ' ORDER BY 1,2').fetchall()
                            for table in ['schema_migrations', 'provider_provinces',
                                          'provider_cities', 'catalog_cache_state']}

            def cycle(label, check_cache=False):
                log = (evidence / (label + '-daemon.log')).open('wb')
                process = subprocess.Popen([str(installed), 'daemon', 'run', '--foreground',
                                            '--config', str(config)], cwd=sandbox, env=env,
                                           stdout=log, stderr=subprocess.STDOUT)
                owned.append(process.pid)
                phase = {'label': label, 'pid': process.pid, 'binary_sha256': digest(installed)}
                report['phases'].append(phase)
                try:
                    deadline = time.monotonic() + 10
                    while time.monotonic() < deadline:
                        assert process.poll() is None, 'owned daemon exited before ready'
                        status = json.loads(run([installed, 'daemon', 'probe', '--config', config, '--verbose']))
                        if status['state'] == 'running':
                            break
                        time.sleep(.15)
                    else:
                        raise AssertionError('owned daemon did not become ready')
                    assert status['config_path'] == str(config)
                    assert status['rpc_endpoint'] == f'tcp://127.0.0.1:{ports[0]}'
                    expected_revision = revisions[1] if label == 'new-upgrade' else revisions[0]
                    assert status['engine_status']['build_version'] == expected_revision[:8]
                    assert status['engine_status']['ready'] is True
                    assert status['lock_metadata']['pid'] == process.pid
                    phase['probe'] = status
                    client = [installed, 'tui', '--config', config, '--rpc-endpoint',
                              f'tcp://127.0.0.1:{ports[0]}', '--pub-endpoint',
                              f'tcp://127.0.0.1:{ports[1]}', '--hmac', 'hmac_key', '--hmac-key', key]
                    shown = run([*client, 'config', 'show'])
                    for expected in ['config_version = 2', '[db]', f'path = "{database}"',
                                     'timezone = "UTC"', 'weather_ttl_seconds = 600',
                                     'name = "P6bProvince-P6bCity"', 'enabled = false']:
                        assert expected in shown, expected
                    phase['known_config_read'] = True
                    if check_cache:
                        found = json.loads(run([*client, '--format', 'json', 'stations', 'search',
                                                'P6b', '--province', 'P6bProvince', '--limit', '10']))
                        assert 'P6bCity' in json.dumps(found), found
                        assert 'P6bProvince' in json.dumps(found), found
                        phase['cached_catalog_read_via_real_engine_rpc'] = True
                    run([installed, 'daemon', 'stop', '--config', config], timeout=18)
                    assert process.wait(timeout=6) == 0
                    phase['graceful_exit'] = process.returncode
                finally:
                    if process.poll() is None:
                        process.terminate()
                        try:
                            process.wait(timeout=4)
                        except subprocess.TimeoutExpired:
                            process.kill()
                            process.wait(timeout=4)
                    phase['final_exit'] = process.returncode
                    log.close()
                    save()
                assert digest(config) == original_config
                assert digest(sidecar) == original_sidecar

            for reservation in reservations:
                reservation.close()
            shutil.copy2(old, installed)
            cycle('old-initialize')
            with sqlite3.connect(database) as db:
                now = int(time.time() * 1000)
                db.execute('INSERT INTO provider_provinces VALUES(?,?,?,?,?)',
                           ('nmc', 'P6B', 'P6bProvince', '/p6b-province', now))
                db.execute('INSERT INTO provider_cities VALUES(?,?,?,?,?,?,?)',
                           ('nmc', 'P6BC', 'P6B', 'P6bProvince', 'P6bCity', '/p6b-city', now))
                db.execute('INSERT INTO catalog_cache_state VALUES(?,?,?,?,?)',
                           ('nmc', 'provinces', '', now, 1))
                db.execute('INSERT INTO catalog_cache_state VALUES(?,?,?,?,?)',
                           ('nmc', 'cities', 'P6B', now, 1))
            seeded = snapshot()
            report['seeded_database_rows'] = seeded
            cycle('old-baseline', True)
            assert snapshot() == seeded
            installed.unlink()
            run(['/usr/bin/ditto', '-x', '-k', candidate / 'Weather.app.zip', prefix])
            installed = prefix / 'Weather.app/Contents/MacOS/weather.app'
            assert digest(installed) == hashes[1]
            run(['/usr/bin/codesign', '--verify', '--deep', '--strict', prefix / 'Weather.app'])
            cycle('new-upgrade', True)
            assert snapshot() == seeded
            shutil.rmtree(prefix / 'Weather.app')
            installed = prefix / 'weather.app'
            shutil.copy2(old, installed)
            assert digest(installed) == hashes[0]
            cycle('old-rollback', True)
            assert snapshot() == seeded
            report['unknown_field_rejection'] = []
            invalid = config_dir / 'unknown-field.toml'
            invalid.write_text('future_p6b = "preserve-me"\n' + config.read_text())
            invalid_hash = digest(invalid)
            for label, binary in [('old', old), ('new', new)]:
                rejected = run([binary, 'daemon', 'run', '--foreground', '--config', invalid], expected=1)
                entry = report['commands'][-1]
                assert 'unknown field' in (entry['stdout'] + entry['stderr'])
                assert digest(invalid) == invalid_hash
                report['unknown_field_rejection'].append({'version': label, 'rejected_without_rewrite': True})
            installed.unlink()
            assert digest(config) == original_config and digest(sidecar) == original_sidecar
            assert snapshot() == seeded
            remaining = []
            for pid in owned:
                try:
                    os.kill(pid, 0)
                    remaining.append(pid)
                except ProcessLookupError:
                    pass
            assert not remaining, remaining
            with sqlite3.connect(database) as db:
                assert db.execute('PRAGMA integrity_check').fetchone() == ('ok',)
                assert db.execute('SELECT COUNT(*) FROM upstream_fetch_log').fetchone()[0] == 0
            report.update(result='PASS within stated CLI/schema/catalog-cache scope',
                          config_sha256=original_config, sidecar_sha256=original_sidecar,
                          invalid_config_sha256=invalid_hash, logical_cache_preserved=True,
                          unknown_sidecar_preserved=True, known_config_preserved=True,
                          upstream_fetches=0, temp_install_removed=True, remaining_owned_pids=remaining)
    except BaseException as error:
        report.update(result='FAIL', failure=repr(error))
        raise
    finally:
        save()
    print(json.dumps({key: value for key, value in report.items() if key != 'commands'}, indent=2))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--old-binary', required=True, type=Path)
    parser.add_argument('--old-source', required=True, type=Path)
    parser.add_argument('--new-candidate', required=True, type=Path)
    parser.add_argument('--new-source', required=True, type=Path)
    parser.add_argument('--evidence', required=True, type=Path)
    verify(parser.parse_args())
