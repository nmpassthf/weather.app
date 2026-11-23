#!/usr/bin/env python3
"""Non-graphical macOS checks. Exit status and logs are not native acceptance."""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import platform
import re
import shlex
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
APP = ['-p', 'weather-app', '--no-default-features']
CHECKS = {
    'default': ['cargo', 'check', '--locked', '-p', 'weather-app'],
    'headless-build': ['cargo', 'check', '--locked', *APP, '--features', 'daemon,tui'],
    'headless-isolation': ['cargo', 'tree', '--locked', *APP, '--features', 'daemon,tui',
                           '--prefix', 'none', '--format', '{p}'],
    'tauri': ['cargo', 'check', '--locked', *APP, '--features', 'daemon,gui-tauri'],
    'gpui-build': ['cargo', 'build', '--locked', *APP, '--features', 'daemon,gui-gpui'],
    'gpui-tui': ['cargo', 'check', '--locked', *APP, '--features', 'daemon,tui,gui-gpui'],
    'coexist': ['cargo', 'check', '--locked', '--workspace', '--all-targets', '--all-features'],
    'clippy': ['cargo', 'clippy', '--locked', '-p', 'weather-app', '-p', 'weather-gpui',
               '--all-targets', '--all-features', '--', '-D', 'warnings'],
    'core-tests': ['cargo', 'test', '--locked', '-p', 'weather-gui-core', '--lib'],
    'gpui-tests': ['cargo', 'test', '--locked', '-p', 'weather-gpui', '--lib',
                   '--features', 'gui-fixtures'],
    'launcher-production-tests': ['cargo', 'test', '--locked', *APP, '--features',
                                  'gui-gpui', '--bin', 'weather-app'],
    'launcher-fixture-tests': ['cargo', 'test', '--locked', *APP, '--features',
                               'gui-fixtures', '--bin', 'weather-app'],
}


def now():
    return datetime.now(timezone.utc).isoformat()


def headless_violation(text):
    # Parse package names, never filesystem paths (launcher lives in src-tauri).
    packages = {m.group(1) for line in text.splitlines()
                if (m := re.match(r'^([\w-]+) v\S+', line))}
    if 'weather-app' not in packages:
        return 'dependency tree is empty or lacks weather-app'
    forbidden = sorted(name for name in packages if name in {'weather-gpui', 'weather-gui-core'}
                       or name.startswith(('gpui', 'tauri', 'wry', 'webkit', 'webview')))
    return 'graphical dependencies enabled: ' + ', '.join(forbidden) if forbidden else None


def run_check(name, command, output):
    log = output / f'{name}.log'
    result = {'command': command, 'status': 'NOT_RUN', 'exit_code': None,
              'log': log.name, 'started_at': now()}
    print(f'[{name}] {shlex.join(command)}', flush=True)
    try:
        with log.open('w') as stream:
            completed = subprocess.run(command, cwd=ROOT, stdout=stream, stderr=subprocess.STDOUT)
        result['exit_code'] = completed.returncode
        result['status'] = 'PASS' if completed.returncode == 0 else 'FAIL'
        if name == 'headless-isolation' and completed.returncode == 0:
            violation = headless_violation(log.read_text())
            if violation:
                result.update(status='FAIL', assertion=violation)
    except OSError as error:
        # A completed command is not PASS when its required evidence is unreadable.
        if result['exit_code'] is not None:
            result['status'] = 'FAIL'
        result['reason'] = str(error)
    result['finished_at'] = now()
    print(f'[{name}] {result["status"]}, exit={result["exit_code"]}; {log}', flush=True)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True, help='new/empty evidence directory')
    parser.add_argument('--only', action='append', choices=CHECKS,
                        help='explicit narrow rerun; omitted checks stay NOT_RUN')
    args = parser.parse_args()
    output = args.output.resolve()
    if output.exists() and any(output.iterdir()):
        parser.error('output must be empty; do not overwrite earlier evidence')
    output.mkdir(parents=True, exist_ok=True)
    report = {
        'schema_version': 1, 'scope': 'non-graphical checks, not native acceptance',
        'platform': platform.system(), 'os_version': platform.mac_ver()[0],
        'architecture': platform.machine(), 'started_at': now(),
        'source_revision': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        'source_status': subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT, text=True),
        'ci_run': {key: os.environ.get(key) for key in ('GITHUB_RUN_ID', 'GITHUB_RUN_ATTEMPT', 'GITHUB_SHA')},
        'cargo_environment': {key: os.environ.get(key) for key in ('CARGO_NET_OFFLINE', 'CARGO_TARGET_DIR')},
        'status': 'NOT_RUN', 'native_status': 'NOT_RUN', 'native_gate': 'OPEN',
        'native_record': 'native-acceptance.md',
        'checks': {name: {'command': cmd, 'status': 'NOT_RUN', 'exit_code': None}
                   for name, cmd in CHECKS.items()},
    }
    (output / 'native-acceptance.md').write_text(
        (ROOT / 'docs/migration/evidence/macos-ci/native-acceptance.md').read_text())

    def save():
        (output / 'results.json').write_text(json.dumps(report, indent=2) + '\n')

    save()
    if platform.system() != 'Darwin':
        report['reason'] = 'macOS required; no checks executed'
        save()
        return 1
    selected = set(args.only or CHECKS)
    for name, command in CHECKS.items():
        if name not in selected:
            continue
        report['checks'][name] = run_check(name, command, output)
        save()
        if report['checks'][name]['status'] != 'PASS':
            report['status'] = report['checks'][name]['status']
            report['finished_at'] = now()
            save()
            return 1
    report['status'] = 'PASS'
    report['scope'] = 'selected non-graphical checks only' if args.only else report['scope']
    report['finished_at'] = now()
    save()
    return 0


if __name__ == '__main__':
    sys.exit(main())
