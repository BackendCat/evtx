"""Compare physical header IDs and XML trees, retaining duplicate IDs in order."""

import argparse
import hashlib
import json
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path


def tree(node):
    # Python prints a newline after each element. Preserve leaf text.
    children = [node.text] if node.text and (not len(node) or node.text.strip()) else []
    for child in node:
        children.append(tree(child))
        if child.tail and child.tail.strip():
            children.append(child.tail)
    return [node.tag, sorted(node.items()), children]


def fingerprint(value):
    return hashlib.sha256(value.encode()).hexdigest()


def fields(root):
    system = root.find('{*}System')
    if system is None:
        return None
    keys = ['EventID', 'EventRecordID', 'Channel', 'Computer']
    values = [system.findtext('{*}' + name) for name in keys]
    provider = system.find('{*}Provider')
    values.append(provider.get('Name') if provider is not None else None)
    values.extend((data.get('Name'), data.text) for data in root.findall('{*}EventData/{*}Data'))
    return values


def digest(xml):
    try:
        root = ET.fromstring(xml)
        value = json.dumps(tree(root))
    except (ET.ParseError, ValueError):
        return None
    # A separate comparison models XML 1.0 newline normalization.
    for node in root.iter():
        if node.text:
            node.text = node.text.replace('\r\n', '\n').replace('\r', '\n')
        if node.tail:
            node.tail = node.tail.replace('\r\n', '\n').replace('\r', '\n')
    return [fingerprint(value), fingerprint(json.dumps(tree(root))),
            fingerprint(json.dumps(fields(root)))]


def windows(samples):
    selected = {}
    for name in ('types.evtx.jsonl', 'samples.jsonl'):
        for line in (samples / 'windows' / name).read_bytes().splitlines():
            item = json.loads(line)
            if item.get('xml') and item.get('record_id') is not None:
                path = item.get('sample', 'windows/types.evtx')
                selected.setdefault(path, []).append((int(item['record_id']),digest(item['xml'])))
    return selected


def rust(binary, path):
    with subprocess.Popen([binary, '-t', '1', '--no-indent', str(path)],
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as child:
        body = []
        number = None
        for line in child.stdout:
            match = re.fullmatch(rb'Record (\d+)\r?\n', line)
            if match:
                if number is not None:
                    yield number, digest(b''.join(body))
                number = int(match[1])
                body = []
            else:
                body.append(line)
        if number is not None:
            yield number, digest(b''.join(body))
        print(path.name, 'rust exit', child.wait(), file=sys.stderr)


def python(path):
    from Evtx.Evtx import Evtx
    with Evtx(str(path)) as log:
        try:
            for item in log.records():
                try:
                    yield item.record_num(), digest(item.xml())
                except Exception as error:
                    print(path.name, 'python record', type(error).__name__, file=sys.stderr)
        except Exception as error:
            print(path.name, 'python iteration', type(error).__name__, file=sys.stderr)


def local(binary, path):
    with subprocess.Popen([binary, '--xml', '--account-json', str(path)],
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        # Drain both pipes together. The largest fixture fits in memory.
        output, account = child.communicate(timeout=120)
    rows = [json.loads(line) for line in account.splitlines()]
    end = 0
    ids = []
    for span in rows:
        if 'start' not in span:
            continue
        assert end == int(span['start']) < int(span['end']), span
        end = int(span['end'])
        if span['kind'] in ('record', 'partial'):
            ids.append((int(span['id']), span.get('source'), span['kind'] == 'partial'))
    assert end == path.stat().st_size
    assert child.returncode == int(any(r.get('damage') for r in rows))
    for (key, source, partial), line in zip(ids, output.splitlines(), strict=True):
        prefix = f'<!-- {source} -->'.encode() if source else b''
        if partial:
            prefix += b'<!-- partial -->'
        assert line.startswith(prefix) and not line.startswith(b'<!--', len(prefix)), (path, key)
        fingerprint = digest(line)
        assert fingerprint, (path, key)
        yield key, fingerprint


def index(rows):
    seen = Counter()
    records = {}
    for key, fingerprint in rows:
        seen[key] += 1
        records[key, seen[key]] = fingerprint
    return records


def cache_file(cache, samples, path):
    # Old basename-only entries can belong to a different file.
    return cache / 'by-path' / path.relative_to(samples).parent / (path.name + '.json')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('samples', type=Path)
    parser.add_argument('cache', type=Path)
    parser.add_argument('--reference')
    parser.add_argument('--reader')
    parser.add_argument("--resume", action="store_true")
    parser.add_argument('--differences', choices=['rust', 'windows', 'python'],
                        help='write differing keys after newline folding to stderr')
    args = parser.parse_args()
    args.cache.mkdir(exist_ok=True)
    totals = Counter()
    golden = windows(args.samples)
    for path in sorted(args.samples.rglob('*.evtx')):
        cache = cache_file(args.cache, args.samples, path)
        if args.reference and not (args.resume and cache.exists()):
            refs = dict(rust=list(rust(args.reference, path)), python=list(python(path)))
            ref = golden.get(path.relative_to(args.samples).as_posix())
            if ref:
                refs['windows'] = ref
            cache.parent.mkdir(parents=True, exist_ok=True)
            cache.write_text(json.dumps(refs))
        if args.reader:
            ours = index(local(args.reader, path))
            counts = Counter(records=len(ours))
            for label, rows in json.loads(cache.read_text()).items():
                other = index(rows)
                shared = ours.keys() & other.keys()
                if label == args.differences:
                    for key in sorted(ours.keys() | other.keys()):
                        if key not in ours:
                            why = 'missing'
                        elif key not in other:
                            why = 'extra'
                        elif other[key] is None:
                            why = 'invalid reference XML'
                        elif ours[key][1] != other[key][1]:
                            why = 'tree'
                        else:
                            continue
                        print(path.relative_to(args.samples), *key, why, file=sys.stderr)
                counts[label + '_only'] = len(other) - len(shared)
                counts['extra_vs_' + label] = len(ours) - len(shared)
                counts[label + '_shared'] = len(shared)
                for i, name in enumerate(['equal','folded','fields']):
                    counts[label + '_' + name] = sum(ours[k][i] == other[k][i] for k in shared if other[k])
                counts[label + '_invalid_xml'] = sum(v is None for v in other.values())
            totals.update(counts)
            print(path.relative_to(args.samples), json.dumps(counts), flush=True)
    if args.reader:
        print('TOTAL', json.dumps(totals))


if __name__ == '__main__':
    main()
