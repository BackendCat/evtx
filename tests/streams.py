"""Cross-check both JSON streams and the documented Sigma example."""

from collections import Counter
import json
from pathlib import Path
import subprocess
import sys


def unique(pairs):
    result = dict(pairs)
    assert len(result) == len(pairs)
    return result


def read(binary, mode, path):
    child = subprocess.run([binary, mode, '--account-json', '--', path.name],
                           cwd=path.parent, capture_output=True, timeout=45)
    errors = Counter()
    start = 0
    expected = []
    raw = path.read_bytes()
    for line in child.stderr.splitlines():
        span = json.loads(line, object_pairs_hook=unique)
        assert span['file'] == path.name
        if span['kind'] in ('unreadable', 'error', 'partial'):
            errors[span['reason']] += 1
            assert 0 <= int(span['at']) <= len(raw)
        if 'start' not in span:
            continue
        end = int(span['end'])
        assert start == int(span['start']) < end
        if span['kind'] == 'zero':
            assert not any(raw[start:end])
        if span['kind'] in ('record', 'partial'):
            assert raw[start:start+4] == b'**\0\0'
            length = (end-start).to_bytes(4, 'little')
            assert raw[start+4:start+8] == length
            if span.get('reason') == 'record size copy':
                assert span['kind'] == 'partial' and raw[end-4:end] == bytes(4)
            else:
                assert raw[end-4:end] == length
            assert int(span['id']) == int.from_bytes(raw[start+8:start+16], 'little')
            expected.append((span['start'], span['id'], span['kind'] == 'partial'))
        start = end
    assert start == len(raw)
    assert child.returncode == int(bool(errors))
    for (at, number, partial), line in zip(expected, child.stdout.splitlines(), strict=True):
        row = json.loads(line, object_pairs_hook=unique)
        if mode == '--sigma':
            assert not partial
            assert (row['__file'], row['__offset'], row['__id']) == (path.name, at, number)
            assert all(type(v) is (int if k == 'EventID' else str) for k, v in row.items())
            if path.name == 'types.evtx' and number == '45':
                design = (Path(__file__).resolve().parents[1] / 'docs/json.md').read_text()
                assert line.decode() in design
        else:
            assert row.get('partial', False) is partial
            assert (row['file'], row['offset'], row['id']) == (path.name, at, number)
            assert row['tree']['name'] == 'Event'
    return len(expected), errors


def main(binary, samples):
    paths = sorted(samples.rglob('*.evtx'))
    assert paths
    print(len(paths), 'files')
    for mode in ['--jsonl', '--sigma']:
        total, refused = 0, 0
        errors = Counter()
        for path in paths:
            n, faults = read(binary, mode, path)
            total += n
            refused += bool(faults)
            errors.update(faults)
        print(mode, total, 'lines,', refused, 'files with errors', errors)


if __name__ == '__main__':
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
