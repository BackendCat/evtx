"""Run commands in sequence. Report warm-cache medians. Run in a private working directory."""

from pathlib import Path
import statistics
import subprocess
import sys
from struct import unpack_from
import time

local, reference, sample = sys.argv[1:]
raw = bytearray(Path(sample).read_bytes())
for at in [0, *range(4096, len(raw), 65536)]:
    raw[at+120] |= 4
nocrc = 'declared-no-crc.evtx'
Path(nocrc).write_bytes(raw)

# The same framing and number of account spans, with a bad opening token.
# This measures a short rejection path, not normal decoding.
early = 'invalid-opening-token.evtx'
for base in range(4096, len(raw), 65536):
    end = base + unpack_from('<I', raw, base + 48)[0]
    at = base + 512
    while at < end:
        size = unpack_from('<I', raw, at + 4)[0]
        assert 28 < size <= end - at
        raw[at + 24] = 255
        at += size
Path(early).write_bytes(raw)

commands = {
    'reference XML': [reference, '-t', '1', '--no-indent', sample],
    'reference XML 8 threads': [reference, '-t', '8', '--no-indent', sample],
    'reference XML with CRC': [reference, '-t', '1', '--validate-checksums', '--no-indent', sample],
    'local XML': [local, '--xml', sample],
    'local XML without CRC': [local, '--xml', nocrc],
    'local early rejection without CRC': [local, '--xml', early],
    'reference JSONL': [reference, '-t', '1', '-o', 'jsonl', sample],
    'local JSONL': [local, '--jsonl', sample],
}
results = {key:[] for key in commands}
for i in range(8):
    for key, args in commands.items():
        start = time.monotonic_ns()
        code = subprocess.run(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode
        elapsed = (time.monotonic_ns()-start)/1e6
        expected = (None if key.startswith('local') else 3 if key.endswith('with CRC') else 0)
        assert (expected is None and code in (0, 1)) or code == expected, (args, code)
        if i:
            results[key].append(elapsed)
for key, times in results.items():
    print(key, round(statistics.median(times),2), 'ms', flush=True)
