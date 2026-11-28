#!/usr/bin/env python3
"""Deliver cached license texts for a locked candidate closure; no legal assessment."""
import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FEATURES = 'daemon,tui,gui-gpui'
SOURCE_INDEX = ROOT / 'scripts/packaging/license-sources/index.json'
# Conventional notice basenames also occur in implementation modules (copying.rs).
CODE_SUFFIXES = frozenset('''
.rs .py .pyi .js .jsx .ts .tsx .c .h .cc .hh .cpp .hpp .cxx .hxx .inc
.m .mm .sh .bash .ps1 .go .java .swift .kt .kts .rb .pl .php .cs .lua
.zig .ex .exs .erl .hs .scala .r .jl .sql .s .metal .wgsl .glsl
'''.split())


def cargo(*args):
    return subprocess.check_output(['cargo', *args, '--locked', '--offline'], cwd=ROOT, text=True)


def selected_packages(target, features):
    selection = ['--no-default-features', '--features', features]
    tree = cargo('tree', '-p', 'weather-app', *selection, '--target', target,
                 '--edges', 'normal,build', '--prefix', 'none', '--format', '{p}')
    keys = {tuple(m.groups()) for line in tree.splitlines()
            if (m := re.match(r'^(\S+) v([^\s]+)', line))}
    metadata = json.loads(cargo('metadata', '--format-version', '1', '--filter-platform', target,
                               '--no-default-features', '--features',
                               ','.join('weather-app/' + f for f in features.split(','))))
    packages = [p for p in metadata['packages'] if (p['name'], p['version']) in keys]
    if len(packages) != len(keys):
        raise ValueError('closure identifiers do not uniquely match cached metadata')
    return packages


def license_files(directory, declared=None):
    files = {p for p in directory.rglob('*') if p.is_file() and
             p.suffix.lower() not in CODE_SUFFIXES and
             re.match(r'^(licen[cs]e|copying|copyright|notice)([._-]|$)', p.name, re.I)}
    # Cargo's explicit declaration is evidence for a nonconventional filename.
    if declared and (directory / declared).is_file():
        files.add(directory / declared)
    normalized = {file.resolve() for file in files}
    if any(not file.is_relative_to(directory.resolve()) for file in normalized):
        raise ValueError('license source escapes cached crate directory')
    return sorted(normalized)


def overlay_documents(package, source, index_path):
    index_path = Path(index_path)
    index = json.loads(index_path.read_text())
    matches = [p for p in index['packages'] if
               (p['name'], p['version']) == (package['name'], package['version'])]
    if not matches:
        return []
    if len(matches) != 1:
        raise ValueError('duplicate license overlay package identity')
    entry = matches[0]
    vcs = source / '.cargo_vcs_info.json'
    if (index['cargo_lock_sha256'] != hashlib.sha256((ROOT / 'Cargo.lock').read_bytes()).hexdigest()
            or entry['source'] != package['source']
            or entry['repository'] != package.get('repository')
            or entry['manifest_sha256'] != hashlib.sha256((source / 'Cargo.toml').read_bytes()).hexdigest()
            or not vcs.is_file() or entry['vcs'] != json.loads(vcs.read_text())):
        raise ValueError('license overlay source identity mismatch')
    documents = []
    for item in entry['files']:
        file = (index_path.parent / item['file']).resolve()
        if not file.is_relative_to(index_path.parent.resolve()):
            raise ValueError('license overlay source escapes index directory')
        relative = Path(item['upstream_path'])
        if relative.is_absolute() or '..' in relative.parts or relative.suffix.lower() in CODE_SUFFIXES:
            raise ValueError('invalid license overlay document path')
        if not re.match(r'^(licen[cs]e|copying|copyright|notice)([._-]|$)', relative.name, re.I):
            raise ValueError('invalid license overlay document name')
        if not file.is_file():
            raise ValueError('license overlay original text missing: ' + item['file'])
        data = file.read_bytes()
        if hashlib.sha256(data).hexdigest() != item['sha256']:
            raise ValueError('license overlay original text hash mismatch')
        documents.append((file, 'upstream/' + relative.as_posix(), dict(item,
            classification=entry.get('classification', 'original-license-notice'),
            repository=entry['repository'], vcs=entry['vcs'], crate_sha256=entry['crate_sha256'],
            manifest_sha256=entry['manifest_sha256'])))
    return documents


def generate(packages, output, target, features, overlay_index=SOURCE_INDEX):
    output.mkdir(parents=True, exist_ok=False)
    gaps = []
    entries = []
    resource_entries = []
    for p in sorted(packages, key=lambda p: (p['name'], p['version'])):
        source = Path(p['manifest_path']).parent.resolve()
        # Workspace code is covered by the repository LICENSE, not a third party.
        if p['source'] is None:
            continue
        key = p['name'] + '-' + p['version']
        texts = []
        documents = [(file, file.relative_to(source).as_posix(), None)
                     for file in license_files(source, p.get('license_file'))]
        # Supplementary notices must survive even when a crate already ships a text.
        if overlay_index is not None:
            documents.extend(overlay_documents(p, source, overlay_index))
        for file, relative, provenance in documents:
            package_payload = output.resolve() / 'texts' / key
            destination = package_payload / relative
            if not destination.resolve().is_relative_to(package_payload):
                raise ValueError('license destination escapes package payload directory')
            destination.parent.mkdir(parents=True, exist_ok=True)
            if not destination.resolve().is_relative_to(package_payload):
                raise ValueError('license destination escapes package payload directory')
            data = file.read_bytes()
            # A notice payload must never leak a cached developer checkout path.
            for private in (str(ROOT), str(Path.home())):
                if private.encode() in data:
                    raise ValueError(f'private path in {key}/{relative}')
            destination.write_bytes(data)
            texts.append({'path': destination.relative_to(output.resolve()).as_posix(),
                          'source_path': relative, 'sha256': hashlib.sha256(data).hexdigest(),
                          **({'provenance': provenance} if provenance else {})})
        issues = []
        if not texts:
            issues.append('no original license/notice text in cached crate')
        elif all(text.get('provenance', {}).get('classification') == 'upstream-declaration-only'
                 for text in texts):
            issues.append('upstream declaration contains links only; original license grant/copyright text unavailable')
        if not p.get('license'):
            issues.append('SPDX expression unavailable; declared license_file requires review')
        if p.get('license_file') and not (source / p['license_file']).is_file():
            issues.append('declared license_file missing: ' + p['license_file'])
        gaps.extend(key + ': ' + issue for issue in issues)
        entries.append(dict(name=p['name'], version=p['version'], source=p['source'],
                            upstream=p.get('repository'), spdx=p.get('license'), texts=texts, gaps=issues))
        if p['name'] == 'gpui-kit-assets':
            # Assets (not AllAssets) embeds exactly the component icon directory.
            resource_entries.append(dict(owner=key, kind='embedded component SVG icons',
                source='src/native_assets.rs; default-icons.txt; assets/icons', texts=texts,
                files=[file_hash(source / 'assets' / icon, source) for icon in
                       sorted((source / 'default-icons.txt').read_text().splitlines()) if icon]))
        if p['name'] in ('gpui-pre-apple', 'gpui-pre-macos', 'gpui-pre') and 'apple-darwin' in target:
            shaders = sorted(source.rglob('*.metal'))
            if shaders:
                resource_entries.append(dict(owner=key, kind='Metal shader sources compiled/embedded by dependency',
                    texts=texts, files=[file_hash(f, source) for f in shaders]))
    artwork = sorted((ROOT / 'weather-renderer/gui-assets').rglob('*.svg'))
    artwork.extend(ROOT / 'weather-renderer/gui-assets/bundle-icons' / name
                   for name in ('128x128.png', '128x128@2x.png', 'icon.icns'))
    resource_entries.append(dict(owner='weather-app', kind='project renderer artwork, icon source and platform bundle variants',
        provenance='weather-renderer/gui-assets/README.md', license='LICENSE',
        files=[file_hash(file, ROOT) for file in artwork]))
    resource_entries.append(dict(owner='weather-app', kind='inline UI SVGs embedded in Rust asset table',
        license='LICENSE', files=[file_hash(ROOT / 'weather-renderer/gpui/src/assets.rs', ROOT)]))
    resource_entries.append(dict(kind='system fonts', distribution='not bundled; OS fallback runtime dependency'))
    resource_entries.append(dict(kind='remote weather images', distribution='runtime provider data, not candidate payload'))
    manifest = dict(schema=1, target=target, features=features.split(','),
        selection='weather-app normal + build dependencies; excludes dev edges; locked offline Cargo tree',
        cargo_lock_sha256=hashlib.sha256((ROOT / 'Cargo.lock').read_bytes()).hexdigest(),
        packages=entries, resources=resource_entries, gaps=gaps, notices_complete=not gaps,
        assessment='Original texts inventory only; no legal conclusion or completeness certification.')
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')
    (output / 'README.txt').write_text('Third-party original license/notice texts: see manifest.json and texts/.\n'
        + ('Missing source texts/metadata (delivery remains OPEN):\n' + '\n'.join(gaps)
           if gaps else 'No missing-text/metadata gaps detected; not legal clearance.') + '\n')
    return manifest


def file_hash(file, base):
    return dict(path=file.relative_to(base).as_posix(), sha256=hashlib.sha256(file.read_bytes()).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target', required=True)
    parser.add_argument('--features', default=FEATURES)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--allow-incomplete', action='store_true', help='audit copies only; retains explicit gaps')
    args = parser.parse_args()
    manifest = generate(selected_packages(args.target, args.features), args.output, args.target, args.features)
    print(f"{len(manifest['packages'])} third parties; {len(manifest['gaps'])} missing-text/metadata gaps")
    if manifest['gaps'] and not args.allow_incomplete:
        raise SystemExit('license delivery OPEN; see output manifest.json gaps (no network fallback)')


if __name__ == '__main__':
    main()
