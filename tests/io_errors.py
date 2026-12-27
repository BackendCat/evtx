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
# Test failed output before other errors that share the same exit status.
with open('/dev/full', 'wb') as full:
    p = subprocess.run([binary, '--summary', '--', sample], stdout=full, stderr=subprocess.PIPE, timeout=10)
    assert p.returncode == 2, 'summary output failure'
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
    invoke('--summary', '--account-json', '--', sample, err=full)
    invoke(*args, sample, err=full)
    for count in (1, 40):
        p = invoke(*args, *([sample] * count), out=full)
        entries = rows(p)
        assert sum(x['kind'] == 'record' for x in entries) == 2 * count
        assert sum(x.get('end') == '69632' for x in entries) == count
        assert any('output failure' in x.get('reason', '') for x in entries)
print('I/O failure and argument checks passed')


def completed(paths, status, count):
    p = invoke('--flat', '--account-json', '--', *paths, status=status)
    lines = p.stdout.splitlines(keepends=True)
    expected = (f'{{"__end":"evtx","records":{count},"status":{status}}}\n').encode()
    assert lines.pop() == expected, f'trailer for {count} records with status {status}'
    assert len(lines) == count and all('__end' not in json.loads(line) for line in lines)
    assert len([x for x in rows(p) if x['kind'] in ('record', 'partial')]) == count


empty = Path('empty.evtx')
empty.write_bytes(b'')
completed([sample, sample], 0, 4)
completed([empty], 1, 0)
completed([empty, sample], 1, 2)
completed([sample, 'missing.evtx', empty], 2, 2)
completed(['missing.evtx'], 2, 0)

# A failed account cannot leave a success marker on the event stream.
with open('/dev/full', 'wb') as full:
    p = invoke('--flat', '--account-json', '--', sample, err=full)
    assert p.stdout and b'__end' not in p.stdout
    invoke('--flat', empty, out=full)  # The first output is the trailer itself.

# Enough records to fill the pipe before the writer can queue the trailer.
cmd = [binary, '--flat', '--', *([sample] * 500)]
with subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
    assert b'__file' in child.stdout.readline()
    child.stdout.close()
    assert child.wait(timeout=10) == 2
    assert child.stderr.read() == b''  # A pager stopped early.
with subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
    assert b'__file' in child.stdout.readline()
    child.kill()
    remaining, _ = child.communicate(timeout=10)
    assert b'__end' not in remaining
print('flat count, status and interrupted stream checks passed')
