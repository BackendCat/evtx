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


def project(items, error=None):
    payload = [
        ('System', [], [('EventID', [], literal('7')), ('EventRecordID', [], literal('900'))]),
        ('EventData', [], items),
        ('UserData', [], [('Session', [('Code', '03')], [('User', [], literal(fx.TEXT))])])
    ]
    data = log(14, b'\0\xff', nodes(fx.NAME + 21, payload))
    assert len(one(data)) == 1
    path = Path('projection.evtx')
    path.write_bytes(data)
    result = subprocess.run([PROGRAM, '--sigma', '--account-json', path],
                            capture_output=True, timeout=10)
    assert result.returncode == int(bool(error))
    rows = [json.loads(line) for line in result.stderr.splitlines()]
    if error:
        assert not result.stdout
        assert any(r.get('reason') == error and r['start'] == '4608' for r in rows)
    else:
        return json.loads(result.stdout)


def flat(items):
    project(items, 'duplicate Sigma field')
    result = subprocess.run([PROGRAM, '--flat', 'projection.evtx'], capture_output=True, timeout=10)
    assert result.returncode == 0, result.stderr
    pairs = json.loads(result.stdout, object_pairs_hook=list)
    assert len(dict(pairs)) == len(pairs)
    return dict(pairs)


def data(name):
    return ('Data', [('Name', name)], literal('value'))


if __name__ == '__main__':
    event = project([data('Target'), data(''), ('Data', [], literal('')), ('Binary', [], ref())])
    assert event['Data[0]'] == event['Target'] == 'value'
    assert event['Data[1]'] == '' and event['Binary'] == '00FF'
    assert event['EventID'] == 7 and event['EventRecordID'] == '900' and event['__id'] == '1'
    assert event['UserData.Session.@Code'] == '03' and event['UserData.Session.User'] == fx.TEXT
    # The view for people keeps what the strict one refuses.
    twice = flat([data('X'), data('X'), data('EventID'), data('__offset')])
    assert twice['X'] == twice.get('X#2') == twice['EventData.EventID'] == 'value'
    assert twice['EventData.__offset'] == 'value' and twice['EventID'] == 7
    project([data('X'), data('X')], 'duplicate Sigma field')
    project([data('EventID')], 'reserved Sigma field')
    project([data('__offset')], 'reserved Sigma field')
    print('Sigma fields and collision checks passed')
