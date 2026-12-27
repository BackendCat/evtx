"""Compares each value with what Windows itself showed for the same event.

usage: windows.py EVTX SAMPLES. SAMPLES is samples/ of omerbenamram/evtx, which has 783 events that Windows rendered.
docs/json.md says where this program writes something else on purpose. Any other difference is a fault.
"""

from collections import defaultdict
import json
from pathlib import Path
import re
from struct import pack
import subprocess
import sys
import xml.etree.ElementTree as ET


def ours(node, path=''):
    path += '/' + node['name'].split(':')[-1]
    values = [(f'{path}@{key.split(":")[-1]}', value) for key, value in node['attributes'] if not key.startswith('xmlns')]
    inner = [child for child in node['children'] if isinstance(child, dict)]
    text = ''.join(child for child in node['children'] if isinstance(child, str))
    if not inner or text.strip():
        values.append((path, text))
    return values + [value for child in inner for value in ours(child, path)]


def theirs(node, path=''):
    path += '/' + node.tag.split('}')[-1]
    values = [(f'{path}@{key.split("}")[-1]}', value) for key, value in node.items()]
    text = ''.join([node.text or '', *(child.tail or '' for child in node)])
    if not len(node) or text.strip():
        values.append((path, text))
    return values + [value for child in node for value in theirs(child, path)]


def ansi(text):
    return b''.join(c.encode('latin-1' if ord(c) < 256 else 'cp1252') for c in text)


def on_purpose(here, there):
    """The differences that docs/json.md names."""
    seen = re.sub('[\0-\x08\x0b\x0c\x0e-\x1f\ufffd\ufffe\uffff]', '_', here.split('\0')[0])
    # An XML parser reads each end of a line as LF.
    if re.sub('\r\n?', '\n', seen).strip() == there.strip():
        return True
    if re.fullmatch(r'-?\d+', here) and there in ('true', 'false'):
        return (int(here) != 0) == (there == 'true')
    if here.startswith('[invalid SYSTEMTIME'):
        return there == '1601-01-01T00:00:00.0000000Z'
    if re.match(r'\d{5}-', here):
        return here[1:] == there or there == '0000-00-00T00:00:00.0000000Z'
    if there in ('-1.#IND', '1.#INF', '-1.#INF'):
        return here == {'-1.#IND': 'NaN', '1.#INF': 'inf', '-1.#INF': '-inf'}[there]
    if re.fullmatch(r'-?\d+(\.\d+)?', here) and re.fullmatch(r'-?\d+(\.\d+)?(e[+-]\d+)?', there) and re.search('[.e]', here + there):
        a, b = float(here), float(there)
        return abs(a - b) <= 1e-6 * abs(b) or abs(b) < 1e-37 and pack('<f', a) == pack('<f', b)
    try:
        return max(map(ord, here), default=0) > 127 and ansi(here) == there.encode('latin-1')
    except UnicodeEncodeError:
        return False


def main(program, samples):
    shown = defaultdict(list)
    for name in ('types.evtx.jsonl', 'samples.jsonl'):
        for line in (samples / 'windows' / name).read_bytes().splitlines():
            event = json.loads(line)
            if event.get('xml'):
                shown[event.get('sample', 'windows/types.evtx')].append((str(event['record_id']), event['xml']))
    events = values = other = 0
    damaged = {'post-Security.evtx', 'security_big_sample.evtx', 'sysmon.evtx'}
    for path, rows in shown.items():
        run = subprocess.run([program, '--jsonl', samples / path], capture_output=True, timeout=60)
        assert run.returncode == int(path in damaged), (path, run.returncode)
        wanted = {number for number, _ in rows}
        assert len(wanted) == len(rows), (path, 'duplicate Windows record')
        # Windows uses the header ID here, not the original EventRecordID.
        # In post-Security a covered record shares an ID with a live one.
        trees = {}
        for event in map(json.loads, run.stdout.splitlines()):
            number = event['id']
            if number in wanted and event.get('source') != 'covered':
                assert number not in trees, (path, number, 'duplicate record')
                trees[number] = ours(event['tree'])
        assert trees.keys() == wanted, (path, wanted - trees.keys())
        for number, xml in rows:
            events += 1
            pairs = list(zip(trees[number], theirs(ET.fromstring(xml)), strict=True))
            values += len(pairs)
            for (place, here), (there_place, there) in pairs:
                assert place == there_place, (path, number, place, there_place)
                if here != there:
                    other += 1
                    assert on_purpose(here, there), (path, number, place, here, there)
    assert events == 783 and values > 20000
    print(values, 'values of', events, 'events as Windows shows them,', other, 'written otherwise on purpose')


if __name__ == '__main__':
    main(sys.argv[1], Path(sys.argv[2]))
