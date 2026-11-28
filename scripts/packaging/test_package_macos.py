#!/usr/bin/env python3
"""Packaging-control/layout unit tests with fake host tools, not artifact/GUI acceptance."""
import json
import os
from pathlib import Path
import plistlib
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
FAKE_TOOL = r'''#!/usr/bin/env python3
import json, os, pathlib, sys
name = pathlib.Path(sys.argv[0]).name
args = sys.argv[1:]
with open(os.environ['TEST_CALLS'], 'a') as f:
    f.write(json.dumps([name, *args]) + '\n')
if name == 'cargo':
    if args[0] == 'metadata':
        packages = [{'name':'weather-app','version':'0.1.4','source':None,'manifest_path':str(pathlib.Path.cwd()/'Cargo.toml')}]
        if os.environ.get('TEST_NOTICE_SOURCE'):
            packages.append(dict(name='missing-fixture', version='1', source='registry+fixture', license='MIT', manifest_path=os.environ['TEST_NOTICE_SOURCE']))
        print(json.dumps({'packages':packages, 'target_directory':os.environ['TEST_TARGET']}))
    elif args[0] == 'tree':
        print('weather-app v0.1.4')
        if os.environ.get('TEST_NOTICE_SOURCE'):
            print('missing-fixture v1')
    elif args[0] == 'build':
        assert '--locked' in args and '--offline' in args
        assert '--remap-path-prefix=' in os.environ['CARGO_ENCODED_RUSTFLAGS']
        assert args[args.index('--features')+1] == 'daemon,tui,gui-gpui'
        assert 'universal-apple-darwin' not in args
        with open(os.environ['TEST_CALLS'], 'a') as f:
            f.write(json.dumps(['build-minimum', os.environ.get('MACOSX_DEPLOYMENT_TARGET')]) + '\n')
elif name == 'rustc':
    print('host: aarch64-apple-darwin')
elif name == 'lipo':
    if '-archs' in args:
        print('x86_64 arm64' if os.environ.get('TEST_UNIVERSAL') else 'arm64')
    else:
        assert '-create' in args
        pathlib.Path(args[args.index('-output')+1]).write_bytes(b'mock merged binary')
elif name == 'otool':
    if '-L' in args:
        print(args[-1] + ':')
        print('\t' + os.environ.get('TEST_DYLIB', '/usr/lib/libSystem.B.dylib') + ' (compatibility version 1.0.0, current version 1.0.0)')
    else:
        print('mock load commands')
elif name == 'ditto':
    if '-c' in args:
        pathlib.Path(args[-1]).write_bytes(b'mock zip')
    else:
        import shutil
        shutil.copytree(args[-2], args[-1])
elif name == 'hdiutil':
    pathlib.Path(args[-1]).write_bytes(b'mock dmg')
'''


class PackageMacosTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name)
        self.tools = self.base / 'bin'
        self.tools.mkdir()
        for name in ('cargo', 'rustc', 'lipo', 'otool', 'codesign', 'ditto', 'hdiutil', 'strip'):
            tool = self.tools / name
            tool.write_text(FAKE_TOOL)
            tool.chmod(0o755)
        self.target = self.base / 'target'
        for profile in ('release', 'debug'):
            binary = self.target / profile / 'weather-app'
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b'mock native binary')
        binary = self.target / 'x86_64-apple-darwin' / 'release' / 'weather-app'
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b'mock intel binary')
        self.out = self.base / 'candidate'
        self.calls = self.base / 'calls.jsonl'
        self.env = {**os.environ, 'PATH': str(self.tools) + os.pathsep + os.environ['PATH'],
                    'TEST_TARGET': str(self.target), 'TEST_CALLS': str(self.calls)}
        for variable in ('MACOSX_DEPLOYMENT_TARGET', 'GPUI_MACOSX_DEPLOYMENT_TARGET',
                         'CI', 'GITHUB_ACTIONS', 'GITHUB_RUN_ID', 'GITLAB_CI'):
            self.env.pop(variable, None)

    def run_package(self, *args):
        return subprocess.run([str(ROOT / 'scripts/package-macos.sh'), '--output', str(self.out), *args],
                              cwd=self.base, env=self.env, capture_output=True, text=True)

    def test_layout_identity_archives_and_signing_order(self):
        result = self.run_package('--target', 'aarch64-apple-darwin', '--profile', 'dev')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        app = self.out / 'Weather.app' / 'Contents'
        info = plistlib.loads((app / 'Info.plist').read_bytes())
        self.assertEqual(info['CFBundleIdentifier'], 'dev.weather.desktop')
        self.assertEqual(info['CFBundleExecutable'], 'weather.app')
        self.assertEqual(info['CFBundleShortVersionString'], '0.1.4')
        self.assertEqual(info['LSMinimumSystemVersion'], '14.0')
        self.assertEqual([p.name for p in (app / 'MacOS').iterdir()], ['weather.app'])
        self.assertEqual((app / 'Resources' / 'icon.icns').read_bytes(),
                         (ROOT / 'weather-renderer/gui-assets/bundle-icons/icon.icns').read_bytes())
        self.assertTrue((app / 'Resources' / 'THIRD_PARTY_NOTICES' / 'manifest.json').is_file())
        self.assertIn('notarized', (app / 'Resources' / 'CANDIDATE.txt').read_text())
        self.assertTrue((self.out / 'Weather.app.zip').is_file())
        self.assertTrue((self.out / 'Weather_0.1.4_aarch64-apple-darwin.dmg').is_file())
        calls = [json.loads(line) for line in self.calls.read_text().splitlines()]
        self.assertEqual([c[1] for c in calls if c[0] == 'build-minimum'], ['14.0'])
        build = next(c for c in calls if c[:2] == ['cargo', 'build'])
        self.assertIn('profile.dev.package.gpui-kit-assets.debug-assertions=false', build)
        self.assertIn('profile.dev.package.rust-embed.debug-assertions=false', build)
        strip = next(i for i, c in enumerate(calls) if c[:2] == ['strip', '-S'])
        sign = next(i for i, c in enumerate(calls) if c[:2] == ['codesign', '--force'])
        archive = next(i for i, c in enumerate(calls) if c[:2] == ['ditto', '-c'])
        self.assertLess(strip, sign)
        self.assertLess(sign, archive)

    def test_explicit_minimum_reaches_build_and_plist(self):
        self.env['MACOSX_DEPLOYMENT_TARGET'] = '12.0'
        result = self.run_package('--target', 'aarch64-apple-darwin')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        info = plistlib.loads((self.out / 'Weather.app/Contents/Info.plist').read_bytes())
        calls = [json.loads(line) for line in self.calls.read_text().splitlines()]
        self.assertEqual(info['LSMinimumSystemVersion'], '12.0')
        self.assertEqual([c[1] for c in calls if c[0] == 'build-minimum'], ['12.0'])

    def test_ci_minimum_default_and_override_precedence(self):
        # Stop at the real wrapper's packaging boundary: no CI archives or artifacts.
        root = self.base / 'ci'
        wrapper = root / '.github/scripts/bundle-macos.sh'
        wrapper.parent.mkdir(parents=True)
        wrapper.write_bytes((ROOT / '.github/scripts/bundle-macos.sh').read_bytes())
        package = root / 'scripts/package-macos.sh'
        package.parent.mkdir()
        package.write_text('#!/bin/bash\n'
                           'printf "%s\\n" "$MACOSX_DEPLOYMENT_TARGET"\n'
                           'exit 73\n')
        package.chmod(0o755)
        env = {**self.env, 'WEATHER_RENDERER': 'gpui', 'TESTED_COMMIT': 'fixture',
               'SOURCE_RUN': 'fixture', 'GITHUB_RUN_ID': 'fixture',
               'RUST_TARGET': 'aarch64-apple-darwin', 'MANIFEST_TARGET': 'fixture',
               'EXPECTED_ARCHS': 'arm64', 'EXPECTED_ARCH_COUNT': '1'}
        for overrides, expected in (
            ({}, '14.0'),
            ({'MACOSX_DEPLOYMENT_TARGET': '12.0'}, '12.0'),
            ({'GPUI_MACOSX_DEPLOYMENT_TARGET': '13.0'}, '13.0'),
            ({'MACOSX_DEPLOYMENT_TARGET': '12.0', 'GPUI_MACOSX_DEPLOYMENT_TARGET': '13.0'}, '13.0'),
            ({'MACOSX_DEPLOYMENT_TARGET': '', 'GPUI_MACOSX_DEPLOYMENT_TARGET': ''}, '14.0'),
        ):
            with self.subTest(overrides=overrides):
                result = subprocess.run(['bash', str(wrapper)], cwd=self.base,
                                        env={**env, **overrides}, capture_output=True, text=True)
                self.assertEqual(result.returncode, 73, result.stderr)
                self.assertEqual(result.stdout.strip(), expected)

    def test_external_dylib_is_rejected_before_archive(self):
        self.env['TEST_DYLIB'] = '/opt/homebrew/lib/libzmq.dylib'
        result = self.run_package('--target', 'aarch64-apple-darwin')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('non-system dylib', result.stderr)
        self.assertFalse((self.out / 'Weather.app').exists())
        self.assertEqual(list(self.out.glob('.stage.*')), [])

    def test_universal_uses_real_targets_and_merges_before_signing(self):
        self.env['TEST_UNIVERSAL'] = '1'
        result = self.run_package('--target', 'universal-apple-darwin')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        calls = [json.loads(line) for line in self.calls.read_text().splitlines()]
        builds = [c for c in calls if c[:2] == ['cargo', 'build']]
        self.assertEqual(len(builds), 2)
        self.assertIn('x86_64-apple-darwin', builds[0])
        self.assertNotIn('--target', builds[1])
        merge = next(i for i, c in enumerate(calls) if c[:2] == ['lipo', '-create'])
        sign = next(i for i, c in enumerate(calls) if c[:2] == ['codesign', '--force'])
        self.assertLess(merge, sign)

    def test_checkout_path_leak_is_rejected(self):
        (self.target / 'release' / 'weather-app').write_bytes(str(ROOT).encode())
        result = self.run_package('--target', 'aarch64-apple-darwin')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('absolute path remains', result.stderr)
        self.assertFalse((self.out / 'Weather.app').exists())

    def missing_notice(self):
        source = self.base / 'notice-source'
        source.mkdir()
        manifest = source / 'Cargo.toml'
        manifest.write_text('[package]\nname="missing-fixture"\nversion="1"\n')
        self.env['TEST_NOTICE_SOURCE'] = str(manifest)

    def test_default_missing_notices_fail_before_build(self):
        self.missing_notice()
        result = self.run_package('--target', 'aarch64-apple-darwin', '--profile', 'dev')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('license delivery OPEN', result.stderr)
        self.assertFalse((self.out / 'Weather.app').exists())
        self.assertNotIn('["cargo", "build"', self.calls.read_text())

    def test_explicit_local_dev_candidate_retains_open_gaps(self):
        self.missing_notice()
        result = self.run_package('--target', 'aarch64-apple-darwin', '--profile', 'dev',
                                  '--allow-incomplete-notices')
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        manifest = json.loads((self.out / 'manifest.json').read_text())
        self.assertFalse(manifest['notices_complete'])
        self.assertEqual(len(manifest['notice_gaps']), 1)
        self.assertIn('missing-fixture-1', manifest['notice_gaps'][0])
        resources = self.out / 'Weather.app/Contents/Resources'
        self.assertIn('LOCAL CANDIDATE ONLY', (resources / 'CANDIDATE.txt').read_text())
        self.assertIn('notices_complete=false', (resources / 'CANDIDATE.txt').read_text())
        notice = json.loads((resources / 'THIRD_PARTY_NOTICES/manifest.json').read_text())
        self.assertEqual(manifest['notice_gaps'], notice['gaps'])
        self.assertEqual(set(manifest) & {'target', 'commit', 'source_run', 'bundle_run'},
                         {'target', 'commit', 'source_run', 'bundle_run'})
        self.assertIn('manifest.json', (self.out / 'SHA256SUMS').read_text())
        for item in manifest['files']:
            import hashlib
            self.assertEqual(hashlib.sha256((self.out / item['path']).read_bytes()).hexdigest(), item['sha256'])

    def test_incomplete_mode_rejected_for_release_and_ci(self):
        for profile, ci in [('release', {}), ('release-lto-static', {}),
                            ('dev', {'CI': 'true'}), ('dev', {'GITHUB_RUN_ID': '123'})]:
            with self.subTest(profile=profile, ci=ci):
                result = subprocess.run([str(ROOT / 'scripts/package-macos.sh'), '--dry-run',
                    '--profile', profile, '--output', str(self.out), '--allow-incomplete-notices'],
                    env={**self.env, **ci}, capture_output=True, text=True)
                self.assertEqual(result.returncode, 2)
                self.assertIn('CI/release forbidden', result.stderr)
                self.assertNotIn('["cargo",', self.calls.read_text())

    def test_ci_refuses_existing_incomplete_candidate(self):
        root = self.base / 'ci'
        wrapper = root / '.github/scripts/bundle-macos.sh'
        wrapper.parent.mkdir(parents=True)
        wrapper.write_bytes((ROOT / '.github/scripts/bundle-macos.sh').read_bytes())
        package = root / 'scripts/package-macos.sh'
        package.parent.mkdir()
        package.write_text('#!/bin/bash\nexit 0\n')
        package.chmod(0o755)
        candidate = root / 'target/gpui-ci/aarch64-apple-darwin'
        candidate.mkdir(parents=True)
        (candidate / 'manifest.json').write_text(json.dumps({'notices_complete': False, 'profile': 'release'}))
        env = {**self.env, 'WEATHER_RENDERER': 'gpui', 'TESTED_COMMIT': 'fixture',
               'SOURCE_RUN': 'fixture', 'GITHUB_RUN_ID': 'fixture', 'RUST_TARGET': 'aarch64-apple-darwin',
               'MANIFEST_TARGET': 'fixture', 'EXPECTED_ARCHS': 'arm64', 'EXPECTED_ARCH_COUNT': '1'}
        result = subprocess.run(['bash', str(wrapper)], env=env, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('CI refuses incomplete notices', result.stderr)
        self.assertFalse((root / 'dist').exists())

    def test_clean_reproduction_never_runs_packaged_binary(self):
        harness = (ROOT / 'scripts/packaging/reproduce-clean-macos.sh').read_text()
        self.assertNotIn(' daemon --version', harness)
        self.assertIn('MACOSX_DEPLOYMENT_TARGET:-14.0', harness)
        self.assertNotIn('Weather_0.1.4_', harness)

    def test_existing_app_not_overwritten(self):
        app = self.out / 'Weather.app'
        app.mkdir(parents=True)
        sentinel = app / 'sentinel'
        sentinel.write_text('keep')
        result = self.run_package('--target', 'aarch64-apple-darwin')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(sentinel.read_text(), 'keep')


if __name__ == '__main__':
    unittest.main(verbosity=2)
