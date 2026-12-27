"""Check that a flat projection cannot silently replace a field."""

import json
from pathlib import Path
from struct import pack, pack_into
import subprocess

from damage import PROGRAM, one
import fixture as fx
from values import element, inline, log, ref, wide


def literal(text):
    raw = wide(text)
    return b'\x05\x01' + pack('<H', len(raw)//2) + raw


def nodes(start, children):
    result = b''
    for tag, attrs, body in children:
        at = start + len(result) + 7
        name = inline(tag, at)
        at += len(name)
        fields = b''
        if attrs:
            at += 4
            for key, text in attrs:
                fields += b'\x06' + inline(key, at+len(fields)+1) + literal(text)
            at += len(fields)
        data = body if isinstance(body, bytes) else nodes(at+1, body)
        result += element(name, data, fields)
    return result


def project(items, extra=(), headers=(), before=()):
    payload = [
        *before,
        ('System', [], [('EventID', [], literal('7')), ('EventRecordID', [], literal('900')), *headers]),
        ('EventData', [], items),
        ('UserData', [], [('Session', [('Code', '03')], [('User', [], literal(fx.TEXT))])]),
        *extra
    ]
    data = log(14, b'\0\xff', nodes(fx.NAME + 21, payload))
    assert len(one(data)) == 1
    path = Path('projection.evtx')
    path.write_bytes(data)
    result = subprocess.run([PROGRAM, '--flat', '--account-json', path], capture_output=True, timeout=10)
    assert result.returncode == 0, result.stderr
    record, end = result.stdout.splitlines()
    assert end == b'{"__end":"evtx","records":1,"status":0}'
    pairs = json.loads(record, object_pairs_hook=list)
    assert len(dict(pairs)) == len(pairs)
    assert '__end' not in dict(pairs)
    return dict(pairs)


def data(name):
    return ('Data', [('Name', name)], literal('value'))


def limits():
    # The four metadata fields also count. The tree still fits both other views.
    payload = [('X' + str(i), [], literal('a')) for i in range(1021)]
    for fields, status in ((payload[:-1], 0), (payload, 1), ([('X' * 4097, [], literal('b'))], 1)):
        content = log(14, b'\0\xff', nodes(fx.NAME + 21, fields))
        assert len(one(content)) == len(one(content, xml=True)) == 1
        path = Path('limits.evtx')
        path.write_bytes(content)
        run = subprocess.run([PROGRAM, '--flat', '--account-json', path], capture_output=True, timeout=10)
        assert run.returncode == status, run.stderr
        lines = run.stdout.splitlines()
        assert json.loads(lines.pop()) == {'__end': 'evtx', 'records': 1 - status, 'status': status}
        assert len(lines) == 1 - status
        if status:
            spans = [s for s in map(json.loads, run.stderr.splitlines()) if s.get('damage')]
            assert len(spans) == 1 and spans[0]['start'] == '4608'
            assert spans[0]['reason'] in ('flat field limit', 'flat field path limit')
            # Mark the same record as unused. A decoded event requested
            # with --recover still counts as lost if it cannot be printed.
            head, block = content[:4096], content[4096:]
            pack_into('<Q', head, 24, 1)
            pack_into('<I', head, 124, fx.crc32(head[:120]))
            pack_into('<QQQQIII', block, 8, 1, 0, 1, 0, 128, 0, 512)
            path.write_bytes(head + fx.checksums(block))
            run = subprocess.run([PROGRAM, '--recover', '--flat-v1', '--account-json', path],
                                 capture_output=True, timeout=10)
            assert run.returncode == 1, run.stderr
            assert run.stdout == b'{"__end":"evtx","records":0,"status":1}\n'
            faults = [s for s in map(json.loads, run.stderr.splitlines()) if s.get('damage')]
            assert len(faults) == 1 and faults[0]['source'] == 'slack', run.stderr
            assert faults[0]['reason'] == spans[0]['reason']


if __name__ == '__main__':
    event = project([data('Target'), data(''), ('Data', [], literal('')), ('Binary', [], ref())])
    assert event['Data[0]'] == event['Target'] == 'value'
    assert event['Data[1]'] == '' and event['Binary'] == '00FF'
    assert event['EventID'] == 7 and event['EventRecordID'] == '900' and event['__id'] == '1'
    assert event['UserData.Session.@Code'] == '03' and event['UserData.Session.User'] == fx.TEXT
    # The second field gets a fresh suffix.
    twice = project([data('X'), data('X'), data('EventID'), data('__offset')])
    assert twice['X'] == twice.get('X#2') == twice['EventData.EventID'] == 'value'
    assert twice['EventData.__offset'] == 'value' and twice['EventID'] == 7
    fake = '{"__end":"evtx","records":0,"status":0}'
    # Exercise the final key, including a name assembled from an attribute.
    direct = [('__end', [], literal('evtx')), ('records', [], literal('0')),
              ('__hidden', [], literal('true')), ('__source', [], literal('covered')),
              ('status', [], literal('0')), ('__partial', [], literal('true'))]
    headers = [('__end', [], literal('evtx')), ('_', [('end', 'evtx')], b'')]
    row = project([data('__end'), ('Data', [('Name', 'text')], literal('\n' + fake + '\n'))],
                  direct, headers)
    assert row['EventData.__end'] == 'value' and row['text'] == '\n' + fake + '\n'
    assert row['Event.__end'] == row['Event.__end#2'] == row['Event.__end#3'] == 'evtx'
    assert '__partial' not in row and row['Event.__partial'] == 'true'
    assert '__hidden' not in row and row['Event.__hidden'] == 'true'
    assert '__source' not in row and row['Event.__source'] == 'covered'
    collision = project([], before=[('EventID', [], literal('other'))])
    assert collision['EventID'] == 'other' and collision['EventID#2'] == 7
    # XML references can escape values, but cannot occur inside names.
    key = 'a\u061cb'
    for tag, attrs in [(key, []), ('Data', [(key, 'value')])]:
        content = log(14, b'\0\xff', nodes(fx.NAME + 21, [('Outer', [], [(tag, attrs, literal(key))])]))
        child = one(content)[0]['children'][0]['children'][0]
        assert child['name'] == tag and child['children'] == [key]
        if attrs:
            assert dict(child['attributes'])[key] == 'value'
        assert one(content, 'not printable as XML', xml=True) == []
    values = log(14, b'\0\xff', nodes(fx.NAME + 21, [('Data', [('Key', key)], literal(key))]))
    item = one(values, xml=True)[0][0]
    assert item.text == item.get('Key') == key
    # A replacement in a namespace can give two attributes the same name.
    for control in ('\x01', '\ufffe', '\uffff'):
        attrs = [('xmlns:p', 'urn:x' + control), ('xmlns:q', f'urn:x[U+{ord(control):04X}]'),
                 ('p:id', 'a'), ('q:id', 'b')]
        content = log(14, b'', nodes(fx.NAME + 21, [('Data', attrs, b'')]))
        child = one(content)[0]['children'][0]
        assert dict(child['attributes']) == dict(attrs)
        assert one(content, 'not printable as XML', xml=True) == []
    attrs[0] = ('xmlns:p', 'urn:x')
    content = log(14, b'', nodes(fx.NAME + 21, [('Data', attrs, b'')]))
    assert one(content, xml=True)[0][0].attrib == {'{urn:x}id': 'a', '{urn:x[U+FFFF]}id': 'b'}
    limits()
    print('flat fields, collisions and end marker checks passed')
