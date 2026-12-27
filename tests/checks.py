"""Check the test drivers without building or modifying any sources."""
import subprocess
import unittest
from unittest.mock import patch

import faults


class Drivers(unittest.TestCase):
    def test_baseline(self):
        failed = subprocess.CompletedProcess([], 1, stderr='AssertionError')
        with patch.object(faults, 'build', return_value=(0, '')), \
             patch.object(faults, 'run_test', return_value=failed):
            with self.assertRaisesRegex(SystemExit, 'failed before any fault'):
                faults.baseline('samples', {'screen.py'})


if __name__ == '__main__':
    unittest.main()
