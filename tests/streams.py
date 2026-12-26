"""Cross-check both JSON streams and the documented flat example."""

from collections import Counter
import json
from pathlib import Path
import subprocess
import sys


def unique(pairs):
    result = dict(pairs)
    assert len(result) == len(pairs)
    return result


def read(binary, mode, path, recover=False):
    child = subprocess.run([binary, mode, *(['--recover'] if recover else []), '--account-json', '--', path.name],
                           cwd=path.parent, capture_output=True, timeout=45)
    errors = Counter()
    start = 0
    expected = []
    raw = path.read_bytes()
    for line in child.stderr.splitlines():
        span = json.loads(line, object_pairs_hook=unique)
        assert span['file'] == path.name
        if span.get('damage'):
            errors[span['reason']] += 1
        if 'reason' in span:
            assert 0 <= int(span['at']) <= len(raw)
        if 'start' not in span:
            continue
        end = int(span['end'])
        assert start == int(span['start']) < end
        if span['kind'] == 'zero':
            assert not any(raw[start:end])
        if span['kind'] == 'unused':
            assert any(raw[start:end])
            # Unused bytes never begin in front of the free offset.
            chunk = 4096 + (start - 4096) // 65536 * 65536
            assert start >= chunk + int.from_bytes(raw[chunk+48:chunk+52], 'little')
        if span['kind'] in ('record', 'partial'):
            assert raw[start:start+4] == b'**\0\0'
            length = (end-start).to_bytes(4, 'little')
            # A record that hides another claims the bytes of both.
            tail = span.get('reason') == 'bytes after end token' and raw[end:end+4] == b'**\0\0'
            size = int.from_bytes(raw[start+4:start+8], 'little')
            assert size > end - start if tail else size == end - start
            if span.get('reason') == 'record size copy':
                assert span['kind'] == 'partial' and raw[end-4:end] == bytes(4)
            elif not tail and span.get('source') != 'covered':
                assert raw[end-4:end] == length
            assert int(span['id']) == int.from_bytes(raw[start+8:start+16], 'little')
            expected.append((span['start'], span['id'], span['kind'] == 'partial', span.get('source')))
        start = end
    assert start == len(raw)
    assert child.returncode == int(bool(errors))
    lines = child.stdout.splitlines()
    if mode == '--flat':
        assert json.loads(lines.pop(), object_pairs_hook=unique) == {
            '__end': 'evtx', 'records': len(expected), 'status': child.returncode}
    for (at, number, partial, origin), line in zip(expected, lines, strict=True):
        row = json.loads(line, object_pairs_hook=unique)
        prefix = '__' if mode == '--flat' else ''
        assert row.get(prefix+'source') == origin
        assert (prefix+'hidden' in row) == (origin in ('covered', 'slack'))
        if mode == '--flat':
            assert '__end' not in row and ('__partial' in row) == partial
            assert (row['__file'], row['__offset'], row['__id']) == (path.name, at, number)
            for key, value in row.items():
                if key == 'EventID':
                    assert type(value) is int or (partial and value == '[missing]'), row
                else:
                    assert type(value) is str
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
    for mode, recover in [('--jsonl', False), ('--flat', False), ('--flat', True)]:
        total, refused = 0, 0
        errors = Counter()
        for path in paths:
            n, faults = read(binary, mode, path, recover)
            total += n
            refused += bool(faults)
            errors.update(faults)
        print(mode, 'recover' if recover else 'default', total, 'lines,', refused, 'files with errors', errors)


if __name__ == '__main__':
    main(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
