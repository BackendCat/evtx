"""Serial, warm-cache median. Run in a private working directory."""

from pathlib import Path
import statistics
import subprocess
import sys
import time

local, reference, sample = sys.argv[1:]
raw = bytearray(Path(sample).read_bytes())
for at in [0, *range(4096, len(raw), 65536)]:
    raw[at+120] |= 4
nocrc = 'declared-no-crc.evtx'
Path(nocrc).write_bytes(raw)

commands = {
    'reference XML': [reference, '-t', '1', '--no-indent', sample],
    'reference XML with CRC': [reference, '-t', '1', '--validate-checksums', '--no-indent', sample],
    'local XML': [local, '--xml', sample],
    'local XML without CRC': [local, '--xml', nocrc],
    'reference JSONL': [reference, '-t', '1', '-o', 'jsonl', sample],
    'local JSONL': [local, '--jsonl', sample],
}
results = {key:[] for key in commands}
for i in range(8):
    for key, args in commands.items():
        start = time.monotonic_ns()
        code = subprocess.run(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode
        elapsed = (time.monotonic_ns()-start)/1e6
        assert code == (1 if key.startswith('local') else 3 if key.endswith('with CRC') else 0), (args,code)
        if i:
            results[key].append(elapsed)
for key, times in results.items():
    print(key, round(statistics.median(times),2), 'ms', flush=True)
