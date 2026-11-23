"""Recorder/isolation regression tests; fake Cargo never launches a GUI."""
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location('check_gpui_macos', Path(__file__).with_name('check-gpui-macos.py'))
CI = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CI)


class GpuiMacosChecksTests(unittest.TestCase):
    def test_headless_parses_packages_not_launcher_paths(self):
        self.assertIsNone(CI.headless_violation('weather-app v0.1.4 (/repo/src-tauri)\ntokio v1.0.0\n'))
        for name in ['weather-gpui', 'weather-gui-core', 'gpui-kit', 'gpui', 'tauri',
                     'tauri-runtime', 'wry', 'webkit2gtk', 'webview2-com']:
            with self.subTest(name=name):
                self.assertIsNotNone(CI.headless_violation(f'weather-app v0.1.4\n{name} v1.0.0\n'))
        for empty in ['', 'error: failed to resolve dependencies', 'tokio v1.0.0']:
            self.assertIsNotNone(CI.headless_violation(empty))

    def test_exit_code_and_failure_log_are_preserved(self):
        with tempfile.TemporaryDirectory() as temp:
            result = CI.run_check('failure', [sys.executable, '-c',
                                  'print("deliberate failure"); raise SystemExit(7)'], Path(temp))
            self.assertEqual(result['exit_code'], 7)
            self.assertEqual(result['status'], 'FAIL')
            self.assertIn('deliberate failure', (Path(temp) / result['log']).read_text())

    def test_empty_and_contaminated_tree_fail_despite_zero_exit(self):
        with tempfile.TemporaryDirectory() as temp:
            for tree in ['', 'weather-app v0.1.4\ngpui-kit v0.10.0']:
                result = CI.run_check('headless-isolation',
                                      [sys.executable, '-c', f'print({tree!r})'], Path(temp))
                self.assertEqual(result['exit_code'], 0)
                self.assertEqual(result['status'], 'FAIL')
                self.assertIn('assertion', result)

    def test_headless_evidence_read_failure_stops_real_recorder(self):
        original_read_text = Path.read_text
        for mode in ('read-error', 'missing-log'):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as temp:
                log = Path(temp).resolve() / 'headless-isolation.log'
                command = [sys.executable, '-c',
                           'print("weather-app v0.1.4")' if mode == 'read-error' else
                           'from pathlib import Path; import sys; Path(sys.argv[1]).unlink()',
                           str(log)]
                checks = {'headless-isolation': command,
                          'later': [sys.executable, '-c', 'print("must not run")']}

                def read_text(path, *args, **kwargs):
                    if path == log and mode == 'read-error':
                        raise OSError('injected evidence log read failure')
                    return original_read_text(path, *args, **kwargs)

                # Run the actual main -> run_check -> subprocess -> log read path.
                # The missing-log case unlinks the child's real output file;
                # only the read-error case injects an I/O error. No Cargo runs.
                with patch.object(sys, 'argv', ['check-gpui-macos.py', '--output', temp]), \
                        patch.object(CI.platform, 'system', return_value='Darwin'), \
                        patch.object(CI, 'CHECKS', checks), \
                        patch.object(Path, 'read_text', read_text):
                    code = CI.main()
                report = json.loads((Path(temp) / 'results.json').read_text())
                result = report['checks']['headless-isolation']
                self.assertIn('read failure' if mode == 'read-error' else log.name,
                              result['reason'])
                self.assertEqual(code, 1)
                self.assertEqual(report['status'], 'FAIL')
                self.assertEqual(result['status'], 'FAIL')
                self.assertEqual(result['exit_code'], 0)  # Preserve the child's actual success.
                self.assertEqual(result['log'], log.name)
                self.assertEqual(report['checks']['later']['status'], 'NOT_RUN')
                self.assertFalse((Path(temp) / 'later.log').exists())
                self.assertEqual(report['native_status'], 'NOT_RUN')
                self.assertEqual(report['native_gate'], 'OPEN')

    def test_missing_tool_is_not_run_not_pass(self):
        with tempfile.TemporaryDirectory() as temp:
            result = CI.run_check('missing', [str(Path(temp) / 'not-installed')], Path(temp))
            self.assertEqual(result['status'], 'NOT_RUN')
            self.assertIsNone(result['exit_code'])
            self.assertIn('reason', result)

    def invoke(self, temp, selected=None, failed=False, system='Darwin'):
        args = ['check-gpui-macos.py', '--output', temp]
        if selected:
            args += ['--only', selected]

        def fake_run(name, command, output):
            return {'status': 'FAIL' if failed else 'PASS', 'exit_code': 9 if failed else 0,
                    'command': command, 'log': f'{name}.log'}

        with patch.object(sys, 'argv', args), patch.object(CI.platform, 'system', return_value=system), \
                patch.object(CI, 'run_check', side_effect=fake_run) as run:
            code = CI.main()
            return code, json.loads((Path(temp) / 'results.json').read_text()), run.call_count

    def test_failed_check_stops_preserving_unrun_and_native_open(self):
        with tempfile.TemporaryDirectory() as temp:
            code, report, count = self.invoke(temp, failed=True)
            self.assertEqual((code, count, report['status']), (1, 1, 'FAIL'))
            self.assertEqual(report['checks']['default']['exit_code'], 9)
            self.assertEqual(report['checks']['headless-build']['status'], 'NOT_RUN')
            self.assertEqual(report['native_status'], 'NOT_RUN')
            self.assertEqual(report['native_gate'], 'OPEN')
            self.assertEqual(len(report['source_revision']), 40)
            self.assertTrue((Path(temp) / report['native_record']).is_file())

    def test_selected_success_does_not_mark_other_checks_or_native_pass(self):
        with tempfile.TemporaryDirectory() as temp:
            code, report, count = self.invoke(temp, selected='headless-isolation')
            self.assertEqual((code, count, report['status']), (0, 1, 'PASS'))
            self.assertEqual(report['checks']['default']['status'], 'NOT_RUN')
            self.assertEqual(report['checks']['headless-isolation']['status'], 'PASS')
            self.assertEqual(report['native_status'], 'NOT_RUN')
            self.assertEqual(report['native_gate'], 'OPEN')
            self.assertIn('selected', report['scope'])

    def test_wrong_platform_and_existing_output_are_not_success(self):
        with tempfile.TemporaryDirectory() as temp:
            code, report, count = self.invoke(temp, system='Linux')
            self.assertEqual((code, count, report['status']), (1, 0, 'NOT_RUN'))
            before = (Path(temp) / 'results.json').read_bytes()
            with self.assertRaises(SystemExit) as raised:
                self.invoke(temp)
            self.assertEqual(raised.exception.code, 2)
            self.assertEqual((Path(temp) / 'results.json').read_bytes(), before)

    def test_commands_use_locked_single_package_headless_and_explicit_features(self):
        for command in CI.CHECKS.values():
            self.assertIn('--locked', command)
            self.assertNotIn('run', command)
        for name in ('headless-build', 'headless-isolation'):
            command = CI.CHECKS[name]
            self.assertNotIn('--workspace', command)
            self.assertEqual(command[command.index('--features') + 1], 'daemon,tui')
        self.assertIn('daemon,gui-gpui', CI.CHECKS['gpui-build'])
        self.assertIn('gui-fixtures', CI.CHECKS['launcher-fixture-tests'])
        self.assertIn('--all-features', CI.CHECKS['coexist'])
        self.assertIn('--lib', CI.CHECKS['gpui-tests'])
        self.assertNotIn('--ignored', CI.CHECKS['gpui-tests'])


if __name__ == '__main__':
    unittest.main()
