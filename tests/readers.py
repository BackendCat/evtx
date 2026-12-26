"""Usage: readers.py EVTX EVTX_DUMP HAYABUSA SAMPLES EXAMPLES

Use Hayabusa 4.6.0 eid-metrics on the reference samples, then compare four
readers on an intact file, its short copy and an edited log. Requires python-evtx.
Run in a temporary directory. Hayabusa can leave diagnostic files.
"""
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from compare import python
from corpora import count, logs


def metrics(reader, path):
    run = subprocess.run([reader, 'eid-metrics', '-q', '-K', '-v', '--threads', '2', '-f', path],
                         capture_output=True, timeout=180)
    text = re.sub(rb'\x1b\[[\d;]*m', b'', run.stdout)
    number = re.search(rb'Total Event Records:\s*([\d,]+)', text)
    assert run.returncode == 0 and number, (path, run.returncode, text[-500:], run.stderr[-500:])
    return int(number[1].replace(b',', b'')), run.stderr[:300]


def main(evtx, dump, hayabusa, samples, examples):
    files = events = 0
    for name, path in logs(Path(samples)):
        n, err = metrics(hayabusa, path)
        local, _, _ = count([evtx, '--jsonl', '--account-json', '--', path])
        if local != n or err:
            print(name, 'evtx', local, 'Hayabusa', n, err)
        files += 1
        events += n
    assert files and events
    print('Hayabusa', files, 'files', events, 'events')
    original = Path(samples, 'Security_short_selected.evtx')
    with tempfile.TemporaryDirectory() as work:
        short = Path(work, 'short.evtx')
        short.write_bytes(original.read_bytes()[:-1])
        for path in (original, short, Path(examples, 'post-Security.evtx')):
            ours = count([evtx, '--jsonl', '--account-json', '--', path])
            rust = count([dump, '-t', '1', '-o', 'jsonl', path])
            print(path.name, 'evtx', ours, 'evtx_dump', rust[:2], 'python-evtx',
                  sum(1 for _ in python(path)), 'Hayabusa', metrics(hayabusa, path))


if __name__ == '__main__':
    main(*sys.argv[1:])
