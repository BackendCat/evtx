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


def digest(xml):
    try:
        value = tree(ET.fromstring(xml))
    except (ET.ParseError, ValueError):
        return None
    return hashlib.sha256(json.dumps(value).encode()).hexdigest()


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
        if span['kind'] == 'record':
            ids.append(int(span['id']))
    assert end == path.stat().st_size
    assert child.returncode in (0, 1)
    for key, line in zip(ids, output.splitlines(), strict=True):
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


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('samples', type=Path)
    parser.add_argument('cache', type=Path)
    parser.add_argument('--reference')
    parser.add_argument('--reader')
    parser.add_argument("--resume", action="store_true")
    args = parser.parse_args()
    args.cache.mkdir(exist_ok=True)
    totals = Counter()
    for path in sorted(args.samples.rglob('*.evtx')):
        cache = args.cache / (path.name + '.json')
        if args.reference and not (args.resume and cache.exists()):
            refs = dict(rust=list(rust(args.reference, path)), python=list(python(path)))
            cache.write_text(json.dumps(refs))
        if args.reader:
            ours = index(local(args.reader, path))
            counts = Counter(records=len(ours))
            for label, rows in json.loads(cache.read_text()).items():
                other = index(rows)
                shared = ours.keys() & other.keys()
                counts[label + '_only'] = len(other) - len(shared)
                counts['extra_vs_' + label] = len(ours) - len(shared)
                counts[label + '_shared'] = len(shared)
                counts[label + '_equal'] = sum(ours[k] == other[k] for k in shared)
                counts[label + '_invalid_xml'] = sum(v is None for v in other.values())
            totals.update(counts)
            print(path.name, json.dumps(counts), flush=True)
    if args.reader:
        print('TOTAL', json.dumps(totals))


if __name__ == '__main__':
    main()
