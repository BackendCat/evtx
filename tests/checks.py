"""Check the test drivers without building or modifying any sources."""
from contextlib import chdir, redirect_stdout
from io import StringIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import runpy
import subprocess
import sys
import unittest
from unittest.mock import patch

import faults
import fixture
import windows


class Drivers(unittest.TestCase):
    def test_misspelled_option(self):
        script = Path(__file__).with_name('readme.py')
        read = Path.read_text

        def typo(path):
            return read(path) + ('\nevtx --flat_v1 Logs\n' if path.name == 'portable.md' else '')

        with patch.object(Path, 'read_text', typo), patch.object(sys, 'argv', [str(script)]):
            with self.assertRaisesRegex(AssertionError, '--flat_v1'):
                runpy.run_path(str(script))

    def test_windows_reference(self):
        samples = Path(self.enterContext(TemporaryDirectory()))
        reference = samples / 'windows'
        reference.mkdir()
        (reference / 'samples.jsonl').write_bytes(b'')
        xml = '<Event>' + '<Data>x</Data>' * 26 + '</Event>'
        tree = {'name': 'Event', 'attributes': [], 'children': [
            {'name': 'Data', 'attributes': [], 'children': ['x']}] * 26}
        rows = [json.dumps({'record_id': i, 'xml': xml}) for i in range(783)]
        lines = [json.dumps({'id': str(i), 'tree': tree}) for i in range(783)]
        for error in ['short', 'status', 'duplicate output', 'duplicate reference', None]:
            with self.subTest(error=error):
                shown, outputs = rows.copy(), lines.copy()
                if error == 'short':
                    shown.pop()
                if error == 'duplicate output':
                    outputs.append(lines[0])
                if error == 'duplicate reference':
                    shown[-1] = rows[0]
                (reference / 'types.evtx.jsonl').write_text('\n'.join(shown))
                result = subprocess.CompletedProcess([], int(error == 'status'),
                                                     stdout='\n'.join(outputs).encode())
                with patch.object(subprocess, 'run', return_value=result), redirect_stdout(StringIO()):
                    if error:
                        with self.assertRaises(AssertionError):
                            windows.main('unused', samples)
                    else:
                        windows.main('unused', samples)

    def test_cdpath(self):
        # A relative invocation must stay in its own checkout.
        tmp = Path(self.enterContext(TemporaryDirectory()))
        chosen, other = tmp / 'chosen', tmp / 'other'
        tools = Path(__file__).resolve().parents[1] / 'tools'
        for root, version in [(chosen, '1.2.3'), (other, '9.8.7')]:
            (root / 'tools').mkdir(parents=True)
            (root / 'MODULE.bazel').write_text(f'    version = "{version}",\n')
            licenses = root / '.cache/upstream'
            licenses.mkdir(parents=True)
            (licenses / 'LICENSE').write_text(f'license {version}\n')
        for script, args in [('release.sh', ['invalid', '/missing']), ('licenses.sh', [])]:
            with self.subTest(script=script):
                (chosen / 'tools' / script).write_bytes((tools / script).read_bytes())
                result = subprocess.run(['/bin/bash', 'tools/' + script, *args], cwd=chosen,
                                        env={'CDPATH': str(other), 'PATH': '/usr/bin:/bin'},
                                        text=True, capture_output=True, timeout=5)
                # Stop at the version guard or the missing NOTICE, before packaging.
                self.assertEqual(result.returncode, 1)
                self.assertIn('1.2.3', result.stdout + result.stderr)
                self.assertNotIn('9.8.7', result.stdout + result.stderr)

    def test_interrupted_benchmark(self):
        self.enterContext(chdir(self.enterContext(TemporaryDirectory())))
        sample = Path('benchmark.evtx')
        sample.write_bytes(fixture.header() + fixture.chunk())
        script = Path(__file__).with_name('speed.py')

        def result(args, **kwargs):
            code = -9 if args[0] == 'local' else 3 if '--validate-checksums' in args else 0
            return subprocess.CompletedProcess(args, code)

        with patch.object(sys, 'argv', [str(script), 'local', 'reference', str(sample)]), \
             patch.object(subprocess, 'run', result):
            with self.assertRaisesRegex(AssertionError, '-9'):
                runpy.run_path(str(script))

    def test_baseline(self):
        failed = subprocess.CompletedProcess([], 1, stderr='AssertionError')
        with patch.object(faults, 'build', return_value=(0, '')), \
             patch.object(faults, 'run_test', return_value=failed):
            with self.assertRaisesRegex(SystemExit, 'failed before any fault'):
                faults.baseline('samples', {'screen.py'})


if __name__ == '__main__':
    unittest.main()
