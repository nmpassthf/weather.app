#!/usr/bin/env python3
"""Record local macOS artifact identities without running the packaged application."""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def digest(path):
    result = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            result.update(block)
    return result.hexdigest()


def generate(output, target, profile, version, minimum):
    app = output / 'Weather.app'
    manifests = sorted((app / 'Contents/Resources').glob('THIRD_PARTY_NOTICES*/manifest.json'))
    if not manifests:
        raise ValueError('missing packaged notice manifests')
    notices = [json.loads(path.read_text()) for path in manifests]
    gaps = [gap for notice in notices for gap in notice['gaps']]
    if gaps and profile != 'dev':
        raise ValueError('incomplete notices cannot be a release-profile package')
    commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    dirty = bool(subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT, text=True))
    artifacts = [output / 'Weather.app.zip', output / f'Weather_{version}_{target}.dmg']
    manifest = dict(schema=1, target=target, commit=commit, source_run=None, bundle_run=None,
                    version=version, profile=profile, renderer='gui-gpui',
                    features=['daemon', 'tui', 'gui-gpui'], source_dirty=dirty,
                    minimum_system_declaration=minimum, minimum_system_runtime='NOT RUN',
                    delivery='LOCAL CANDIDATE ONLY — DO NOT DISTRIBUTE OR PUBLISH',
                    signing='ad-hoc integrity only; not Developer ID/notarized',
                    notices_complete=not gaps, notice_gaps=gaps,
                    runtime_install_upgrade_rollback_uninstall='NOT RUN',
                    cargo_lock_sha256=digest(ROOT / 'Cargo.lock'),
                    files=[dict(path=p.relative_to(output).as_posix(), bytes=p.stat().st_size,
                                sha256=digest(p)) for p in [*sorted(app.rglob('*')), *artifacts]
                           if p.is_file()])
    (output / 'manifest.json').write_text(json.dumps(manifest, sort_keys=True, indent=2) + '\n')
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    for name in ('target', 'profile', 'version', 'minimum'):
        parser.add_argument('--' + name, required=True)
    args = parser.parse_args()
    generate(args.output, args.target, args.profile, args.version, args.minimum)


if __name__ == '__main__':
    main()
