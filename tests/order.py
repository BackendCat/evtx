"""Exercise the serial path, worker queue, pending byte cap and failed sinks."""

import json
import os
from pathlib import Path
import subprocess
import sys

import fixture
from values import log, ref

binary = Path(sys.argv[1]).resolve()
cpus = os.sched_getaffinity(0)
if len(cpus) < 2:
    print('Only one CPU available. Skipping comparison across CPU counts.', file=sys.stderr)


def run(path, mode, affinity, out=subprocess.PIPE, err=subprocess.PIPE):
    os.sched_setaffinity(0, affinity)
    try:
        assert os.sched_getaffinity(0) == affinity
        r = subprocess.run([binary, mode, '--account-json', path], stdout=out,
                           stderr=err, timeout=30)
        return r.returncode, r.stdout, r.stderr
    finally:
        os.sched_setaffinity(0, cpus)


def compare(path):
    for mode in ['--xml', '--jsonl', '--flat']:
        baseline = run(path, mode, {min(cpus)})
        assert baseline[0] in (0, 1), baseline[2][-300:]
        assert run(path, mode, cpus) == baseline, (path, mode)


# A slow oversized batch leads the queue. More chunks follow than fit
# in the window, with a torn frame and a short read at the physical end.
path = Path('ordered.evtx')
large = log(2, b'a' * 24000, ref() * 35)[4096:]
torn = fixture.chunk(9)
at = int.from_bytes(torn[44:48], 'little')
torn[at-4:at] = bytes(4)
chunks = [fixture.chunk(2*i+1) for i in range(53)]
chunks[0] = large
chunks[4] = fixture.checksums(torn)
chunks[30] = large
path.write_bytes(fixture.header(len(chunks)) + b''.join(chunks)[:-1])
compare(path)
code, output, account = run(path, '--xml', cpus)
lines = output.splitlines()
assert code == 1 and len(lines) == 104
assert len(lines[0]) > 512 * 1024 and lines[7].startswith(b'<!-- partial -->')
assert json.loads(account.splitlines()[-1])['end'] == str(path.stat().st_size)
with open('/dev/full', 'wb') as full:
    assert run(path, '--xml', cpus, err=full)[0] == 2
    code, _, account = run(path, '--xml', cpus, out=full)
    assert code == 2 and b'output failure' in account
    assert json.loads(account.splitlines()[-1])['end'] == str(path.stat().st_size)
print('ordered output, oversized batch, torn frame, short chunk and failed sinks passed')
if len(sys.argv) > 2:
    paths = sorted(Path(sys.argv[2]).rglob('*.evtx'))
    assert paths
    for path in paths:
        compare(path)
    print(len(paths), 'files, all modes equal on one and', len(cpus), 'available CPUs')
