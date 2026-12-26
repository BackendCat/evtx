"""Separate input, event output and account failures on Linux."""

import json
from pathlib import Path
import subprocess
import sys

import fixture


binary = Path(sys.argv[1]).resolve()
sample = Path('-sample.evtx')
sample.write_bytes(fixture.header() + fixture.chunk())


def invoke(*arguments, out=subprocess.PIPE, err=subprocess.PIPE, status=2):
    p = subprocess.run([binary, *arguments], stdout=out, stderr=err, timeout=10)
    assert p.returncode == status, (arguments, p.returncode)
    return p


def rows(p):
    return [json.loads(line) for line in p.stderr.splitlines()]


assert b'usage' in invoke('--help', status=0).stdout
assert b'usage' in invoke('--unknown').stderr
assert b'usage' in invoke().stderr
assert rows(invoke('--account-json', b'\xff'))[0]['reason'] == 'path is not UTF-8'
args = ['--account-json', '--']
p = invoke('--jsonl', *args, 'missing.evtx', '/dev/null', sample)
assert len(p.stdout.splitlines()) == 2
assert [x['kind'] for x in rows(p)[:2]] == ['error', 'error']
args.insert(0, '--jsonl')
assert len(invoke(*args, sample, sample, status=0).stdout.splitlines()) == 4
with open('/dev/full', 'wb') as full:
    # Without an account there is one line that says so, and the overview fails too.
    p = invoke('--flat', '--', sample, out=full)
    assert b'not all events were written' in p.stderr and p.stderr.count(b'\n') == 1
    invoke('--', sample, out=full)
    invoke(*args, sample, err=full)
    for count in (1, 40):
        p = invoke(*args, *([sample] * count), out=full)
        entries = rows(p)
        assert sum(x['kind'] == 'record' for x in entries) == 2 * count
        assert sum(x.get('end') == '69632' for x in entries) == count
        assert any('output failure' in x.get('reason', '') for x in entries)
print('I/O failure and argument checks passed')
