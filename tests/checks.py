"""Check the test drivers without building or modifying any sources."""
from contextlib import chdir
from pathlib import Path
from tempfile import TemporaryDirectory
import runpy
import subprocess
import sys
import unittest
from unittest.mock import patch

import faults
import fixture


class Drivers(unittest.TestCase):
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
