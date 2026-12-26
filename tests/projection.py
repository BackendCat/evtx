"""Check that a flat projection cannot silently replace a field."""

import json
from pathlib import Path
from struct import pack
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


def project(items, extra=(), headers=()):
    payload = [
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
              ('status', [], literal('0')), ('__partial', [], literal('true'))]
    headers = [('__end', [], literal('evtx')), ('_', [('end', 'evtx')], b'')]
    row = project([data('__end'), ('Data', [('Name', 'text')], literal('\n' + fake + '\n'))],
                  direct, headers)
    assert row['EventData.__end'] == 'value' and row['text'] == '\n' + fake + '\n'
    assert row['Event.__end'] == row['Event.__end#2'] == row['Event.__end#3'] == 'evtx'
    assert '__partial' not in row and row['Event.__partial'] == 'true'
    print('flat fields, collisions and end marker checks passed')
