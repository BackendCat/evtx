#!/usr/bin/env python3
"""Every event that is read comes out in every format, with the same text, or the status says that it didn't.

usage: formats.py EVTX FOLDER|TGZ...
Takes each .evtx file in the folders. The XML goes through a strict parser, so a character
that XML can't hold would stop it.
"""

from contextlib import ExitStack
import json
from tempfile import TemporaryFile
from corpora import logs
from pathlib import Path
import re
import subprocess
import sys
from xml.etree import ElementTree

FORMATS = ['--jsonl', '--xml', '--flat', '--sigma']
# These leave an event out of --sigma only, since its field names would be a guess.
FIELDS = {'duplicate Sigma field', 'reserved Sigma field'}
HALF = b'<!-- partial -->'


def named(text):
    """The text as XML shows it: a character without a form there has its name."""
    return re.sub('[\x00-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]', lambda m: f'[U+{ord(m[0]):04X}]', text)


def from_json(item):
    """All names, attributes and texts in their order. Neighbouring texts are one, as in XML."""
    found, text = [('begin', item['name'].split(':')[-1])], ''
    for name, value in item['attributes']:
        if name != 'xmlns' and not name.startswith('xmlns:'):
            found.append((name.split(':')[-1], named(value)))
    for child in item['children']:
        if isinstance(child, str):
            text += child
        else:
            found += [('text', named(text)), *from_json(child)]
            text = ''
    return found + [('text', named(text)), ('end', '')]


def from_xml(item):
    found = [('begin', item.tag.split('}')[-1])]
    found += [(name.split('}')[-1], value) for name, value in item.attrib.items()]
    text = item.text or ''
    for child in item:
        found += [('text', text), *from_xml(child)]
        text = child.tail or ''
    return found + [('text', text), ('end', '')]


def values(tree):
    """Each text and attribute of an event, for the flat formats."""
    texts = {''.join(c for c in tree['children'] if isinstance(c, str))}
    texts |= {value for name, value in tree['attributes'] if not name.startswith('xmlns')}
    for child in tree['children']:
        if not isinstance(child, str):
            texts |= values(child)
    return texts - {''}


def unique(pairs):
    fields = dict(pairs)
    assert len(fields) == len(pairs), 'duplicate JSON key'
    return fields


def rows(stream):
    for line in stream:
        assert line.endswith(b'\n') and len(line) <= 8388608
        yield json.loads(line, object_pairs_hook=unique)


def check(evtx, path, count):
    # Drain stdout together, with stderr on disk. A single log can expand
    # to more than a gigabyte across four views.
    with ExitStack() as stack:
        accounts, readers = {}, {}
        for mode in FORMATS:
            account = stack.enter_context(TemporaryFile())
            child = stack.enter_context(subprocess.Popen(
                [evtx, mode, '--account-json', '--', path], stdout=subprocess.PIPE, stderr=account))
            accounts[mode], readers[mode] = account, child
        expected = compare(readers, path, count)
        for mode, child in readers.items():
            status = child.wait(timeout=60)
            accounts[mode].seek(0)
            audit(path, mode, rows(accounts[mode]), status, expected)
        return expected


def compare(readers, path, count):
    trees = rows(readers['--jsonl'].stdout)
    flat = rows(readers['--flat'].stdout)
    rules = rows(readers['--sigma'].stdout)
    rule = next(rules, None)
    expected = []
    for whole, line, shown in zip(trees, readers['--xml'].stdout, flat, strict=True):
        at = whole['offset']
        assert line.endswith(b'\n') and len(line) <= 8388608
        assert from_xml(ElementTree.fromstring(line)) == from_json(whole['tree']), (path, at, 'XML')
        assert (shown['__file'], shown['__offset'], shown['__id']) == (str(path), at, whole['id'])
        partial = whole.get('partial', False)
        assert ('__partial' in shown) == partial, (path, at, 'flat mark')
        odd = any(named(v) != v for v in values(whole['tree']))
        assert line.startswith(HALF) == (odd or partial), (path, at, 'XML mark')
        included = rule is not None and rule['__offset'] == at
        if included:
            assert not partial and rule == shown, (path, at, 'Sigma')
            rule = next(rules, None)
        expected.append((at, whole['id'], partial, odd, included))
        count['events'] += 1
        count['with controls'] += odd
        count['not for rules'] += not included
    assert rule is None, (path, 'extra Sigma output')
    return expected


def audit(path, mode, spans, status, expected):
    damage, end, index = False, 0, 0
    for span in spans:
        assert span['file'] == str(path)
        damage |= span.get('damage', False)
        if 'start' not in span:
            continue
        assert end == int(span['start']) < int(span['end']), (path, mode, span)
        end = int(span['end'])
        event = span['kind'] in ('record', 'partial')
        if index == len(expected) or span['start'] != expected[index][0]:
            assert not event, (path, mode, span)
            continue
        at, number, partial, odd, included = expected[index]
        index += 1
        if mode == '--sigma' and not included:
            assert status == 1 and span['kind'] == 'unreadable' and span['damage'], (path, at, span)
            assert span['reason'] in FIELDS or partial, (path, at, span)
        else:
            marked = partial or mode == '--xml' and odd
            assert event and span['id'] == number and (span['kind'] == 'partial') == marked, (path, mode, span)
    assert end == path.stat().st_size and index == len(expected), (path, mode, index)
    assert status == int(damage), (path, mode, status)


def main(evtx, *folders):
    for folder in folders:
        count = dict.fromkeys(['files', 'events', 'with controls', 'not for rules'], 0)
        for name, path in logs(Path(folder)):
            try:
                events = check(evtx, path, count)
                if name == 'dicovery_4661_net_group_domain_admins_target.evtx':
                    assert len(events) == 63 and all(row[4] for row in events)
                    assert sum(row[3] for row in events) == 16
            except Exception:
                print('failed on', name, file=sys.stderr)
                raise
            count['files'] += 1
        assert count['files'], 'no logs found'
        print(Path(folder).name, ', '.join(f'{n} {what}' for what, n in count.items()), flush=True)


if __name__ == '__main__':
    main(*sys.argv[1:])
