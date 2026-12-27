"""Hidden data, raw chunk boundaries and the per-file trust table."""
from datetime import date
import json
import os
from pathlib import Path
from struct import pack_into, unpack_from
import subprocess

from damage import PROGRAM, LAST, FREE
import fixture as fx
from projection import literal, nodes
from values import log


def run(*args, status=0):
    p = subprocess.run([PROGRAM, *args], capture_output=True, timeout=30)
    assert p.returncode == status, (p.returncode, args, p.stderr[-500:])
    return p.stdout.decode().splitlines(), p.stderr.splitlines()


def events(data, *flags, status=0, mode='--flat'):
    path.write_bytes(data)
    lines, account = run(mode, '--account-json', *flags, path, status=status)
    rows = list(map(json.loads, lines))
    if mode == '--flat':
        assert rows.pop() == {'__end': 'evtx', 'records': len(rows), 'status': status}
    at = 0
    published = []
    for part in map(json.loads, account):
        if 'start' in part:
            assert at == int(part['start']) < int(part['end']), part
            at = int(part['end'])
            if part['kind'] in ('record', 'partial'):
                published.append(part)
    assert at == len(data) and len(rows) == len(published)
    key = '__' if mode == '--flat' else ''
    for span, row in zip(published, rows):
        assert span['start'] == row[key+'offset']
        assert span.get('source') == row.get(key+'source')
        assert (span['kind'] == 'partial') == (key+'partial' in row)
    return rows


def summary(data, *flags, status=0):
    path.write_bytes(data)
    (header, line), _ = run('--summary', *flags, path, status=status)
    row = dict(zip(header.split('\t'), line.split('\t'), strict=True))
    assert row['status'] == str(status)
    return row


path = Path('triage.evtx')
for suffix, year in [('+01:00', '1970'), ('.123456700Z', '1970'), ('.1234567Z', '2026'), ('Z', '2026')]:
    stamp = '2026-12-26T08:00:00' + suffix
    payload = [('System', [], [('TimeCreated', [('SystemTime', stamp)], b'')])]
    row = summary(log(14, b'\0\xff', nodes(fx.NAME + 21, payload)))
    assert row['first_utc'].startswith(year), row
    _, digest = run('--flat', path)
    assert row['first_utc'][:19].encode() in digest[0], (stamp, digest)
    lines, _ = run(path)
    assert any(row['first_utc'][:19] in line for line in lines), (stamp, lines)

block = fx.chunk()
whole = fx.record(9, b'', 1, b'o\0k\0')
broken = fx.record(10, b'', 1, b'a\0\0\xd8b\0')
block[FREE+3:FREE+3+len(whole)] = whole
block[FREE+200:FREE+200+len(whole)] = whole[:-4] + bytes(4)
block[-len(broken):] = broken
data = fx.header() + block
assert len(events(data)) == 2
first, second, stale, damaged = events(data, '--recover')
assert '__hidden' not in first and '__hidden' not in second
assert '__hidden' not in stale and '__hidden' not in damaged
assert stale['__source'] == damaged['__source'] == 'slack'
assert '__partial' not in stale and damaged['__partial'] == 'true'
a, b = events(data, '--recover', mode='--json')[2:]
assert b['partial'] is True and 'partial' not in a and 'hidden' not in a and 'hidden' not in b
row = summary(data, '--recover')
assert (row['events'], row['hidden'], row['slack'], row['partial'], row['gaps']) == ('4', '0', '2', '1', '0')
assert summary(data)['slack'] == '2'
# Following a suggested command must keep the records just counted.
for flags, status in [(('--recover',), 0), (('--carve',), 1), (('--carve', '--recover'), 1)]:
    lines, _ = run(*flags, path, status=status)
    calls = [line.split()[1:] for line in lines if line.startswith('  evtx ')]
    assert calls == [[mode, *flags, str(path)] for mode in ('--flat', '--summary', '--account')]
    flat, _ = run(*calls[0], status=status)
    assert json.loads(flat[-1])['records'] == (4 if '--recover' in flags else 2)
# Old bytes that can't be read any more are usual in a healthy log. So is a
# record inside another one there. Neither is damage, and nothing was hidden.
outer = bytearray(fx.record(11, b'', 1, bytes(200)))
outer[24:28] = b'torn'
outer[60:60+len(whole)] = whole
block = fx.chunk()
block[FREE+3:FREE+3+len(outer)] = outer
found = events(fx.header()+block, '--recover')
assert [(r['__id'], r.get('__source'), r.get('__hidden')) for r in found] == [
    ('1', None, None), ('2', None, None), ('9', 'slack', None)]
lines, account = run('--recover', '--account-json', path)
torn = [part for part in map(json.loads, account) if part['kind'] == 'unreadable']
assert torn and all(part['source'] == 'slack' and 'damage' not in part for part in torn), torn
assert 'No damage detected' in '\n'.join(run('--recover', path)[0])
# Extra chunks are read even without --recover. This is normal on an open log.
rows = events(fx.header()+fx.chunk()+fx.chunk(3))
assert [r.get('__source') for r in rows] == [None, None, 'extra', 'extra']
assert all('__hidden' not in r for r in rows)
# The first chunk signature crosses a read, the second chunk ends early.
raw = b'x'*65532 + fx.chunk() + b'xxx' + fx.chunk(3)[:FREE]
rows = events(raw, '--carve', status=1)
assert [r['__id'] for r in rows] == list('1234')
assert all(r['__source'] == 'carved' and '__partial' not in r for r in rows)
assert int(rows[0]['__offset']) == 65532 + 512
assert events(b'x'*65536, '--carve', status=1) == []
# Header sizes used to hide the second record also overwrite its trailer.
block = fx.chunk(value=b'a\0\0\xd8b\0')
end, = unpack_from('<I', block, 48)
for i in (516, end-4):
    pack_into('<I', block, i, end-512)
outer, inner = events(fx.header()+fx.checksums(block), status=1)
assert inner['__source'] == 'covered' and inner.get('__hidden') == inner.get('__partial') == 'true'
# Even good text needs the partial mark if neither size explains the trailer.
block = fx.chunk()
end = FREE + 4
pack_into('<I', block, 516, end-512)
pack_into('<I', block, FREE-4, 77)
pack_into('<I', block, FREE, end-512)
pack_into('<I', block, 48, end)
outer, inner = events(fx.header()+fx.checksums(block), status=1)
assert inner.get('__partial') == inner.get('__hidden') == 'true'
# A one-tick reversal is enough. First and last are in log order.
block = fx.chunk()
pack_into('<Q', block, LAST+8, 4)
pack_into('<Q', block, LAST+16, 116444735999999999)
row = summary(fx.header()+fx.checksums(block), status=1)
assert row['gaps'] == row['back'] == '1' and row['resets'] == '0'
assert row['first_utc'] == '1970-01-01 00:00:00.0000000'
assert row['last_utc'] == '1969-12-31 23:59:59.9999999'
assert (row['back_max'], row['back_at']) == ('0.0000001', '1970-01-01 00:00:00.0000000')
assert (row['first_id'], row['last_id']) == ('1', '4')
# Of two steps the larger one is told, also over a leap day.
block = fx.chunk(3)
for at, when in ((512, '2024-02-28'), (LAST, '2024-02-27')):
    ticks = (date.fromisoformat(when) - date(1601, 1, 1)).days * 864000000000
    pack_into('<Q', block, at+16, ticks)
first = fx.chunk()
pack_into('<Q', first, LAST+16, (date(2024, 3, 1) - date(1601, 1, 1)).days * 864000000000)
row = summary(fx.header(2) + fx.checksums(first) + fx.checksums(block))
assert (row['back'], row['back_max'], row['back_at']) == ('2', '172800.0000000', '2024-03-01 00:00:00.0000000')
header = fx.header(3)
pack_into('<QQ', header, 8, 1, 0)
pack_into('<I', header, 124, fx.crc32(header[:120]))
newest = fx.chunk(5)
pack_into('<Q', newest, LAST+16, 116444736010000000)
row = summary(header + fx.checksums(newest) + fx.chunk() + fx.chunk(3))
assert row['gaps'] == row['back'] == row['resets'] == '0'
assert row['last_utc'] == '1970-01-01 00:00:01.0000000'
assert (row['first_id'], row['last_id'], row['back_max']) == ('1', '6', '-')
# An empty chunk does not break a sequence or hide a gap or a wrap.
empty = bytearray(65536)
pack_into('<8s32xIII', empty, 0, b'ElfChnk', 128, 0, 512)
fx.checksums(empty)
row = summary(fx.header(3) + fx.chunk() + empty + fx.chunk(5), status=1)
assert row['gaps'] == '1'
_, account = run('--summary', '--account-json', path, status=1)
assert any(r.get('reason') == 'chunk out of sequence' and r['at'] == '135176'
           for r in map(json.loads, account))
header = fx.header(3)
pack_into('<Q', header, 24, 5)
pack_into('<I', header, 124, fx.crc32(header[:120]))
assert summary(header + fx.chunk() + empty + fx.chunk(3))['gaps'] == '0'
header = fx.header(4)
for oldest, order in [(2, (5, 0, 1, 3)), (1, (5, 0, 1, 3)),
                      (2, (0, 5, 1, 3)), (1, (5, 1, 3, 0)), (3, (1, 3, 5, 0))]:
    pack_into('<QQQ', header, 8, oldest, oldest-1, 7)
    pack_into('<I', header, 124, fx.crc32(header[:120]))
    row = summary(header + b''.join(fx.chunk(n) if n else empty for n in order))
    assert (row['first_id'], row['last_id'], row['resets']) == ('1', '6', '0')
pack_into('<QQQ', header, 8, 1, 0, 9)
pack_into('<I', header, 124, fx.crc32(header[:120]))
row = summary(header + fx.chunk(7) + fx.chunk() + fx.chunk(3) + empty, status=1)
assert row['gaps'] == '1'
_, account = run('--summary', '--account-json', path, status=1)
assert any(r.get('reason') == 'broken circular sequence' and r['at'] == '135184'
           for r in map(json.loads, account))
# Adjacent text nodes form one scalar. A duplicate or nested element does not.
def split(text):
    return b''.join(map(literal, text))


for channel, number, expected in [('Security', '1102', 'Security'), ('System', '104', 'Other')]:
    fields = [('Provider', [('Name', 'Microsoft-Windows-Eventlog')], b''),
              ('EventID', [], split(number)), ('EventRecordID', [], split('740'))]
    plain = ('Channel', [], split(channel))
    for channels, valid in [([plain], True), ([plain, plain], False),
                            ([('Channel', [], [plain])], False)]:
        payload = [('System', [], fields + channels),
                   ('UserData', [], [('LogFileCleared', [], [('Channel', [], split('Other'))])])]
        row = summary(log(14, b'', nodes(fx.NAME + 21, payload)))
        assert row['first_id'] == '740'
        assert row[number] == str(int(valid))
        assert json.loads(row['clear_targets']) == ([expected] if valid else [])


for channel, number, provider, n in [('Security', '1102', 'Eventlog', '1'),
                                     ('Security', '01102', 'EventLog', '1'),
                                     ('System', '00104', 'Eventlog', '1'),
                                     ('System', '104', 'Eventlog', '1'),
                                     ('Security', '104', 'Eventlog', '0'),
                                     ('System', '104', 'Other', '0')]:
    payload = [('System', [], [('Provider', [('Name', 'Microsoft-Windows-'+provider)], b''),
                                ('Channel', [], literal(channel)), ('EventID', [], literal(number))])]
    row = summary(log(14, b'\0\xff', nodes(fx.NAME + 21, payload)))
    assert row[str(int(number))] == n, row
    want = [] if n == '0' else ['Security' if int(number) == 1102 else None]
    assert json.loads(row['clear_targets']) == want
payload[0][2][0] = ('Provider', [('Name', 'Microsoft-Windows-Eventlog')], b'')
target = 'Other\tLog\n'
payload.append(('UserData', [], [('LogFileCleared', [], [('Channel', [], literal(target))])]))
row = summary(log(14, b'\0\xff', nodes(fx.NAME + 21, payload)))
assert json.loads(row['clear_targets']) == [target]
# The ninth target must leave a visible indication. Also exercises the worker path.
blocks = []
for i in range(1, 10):
    payload[1] = ('UserData', [], [('LogFileCleared', [], [('Channel', [], literal(str(i)))])])
    block = log(14, b'\0\xff', nodes(fx.NAME + 21, payload))[4096:]
    pack_into('<QQQQ', block, 8, i, i, i, i)
    pack_into('<Q', block, 520, i)
    blocks.append(fx.checksums(block))
h = fx.header(9)
pack_into('<Q', h, 24, 10)
pack_into('<I', h, 124, fx.crc32(h[:120]))
row = summary(h + b''.join(blocks))
assert row['104'] == '9' and json.loads(row['clear_targets']) == list('12345678') + [None]
folder = Path('many')
folder.mkdir()
for i in range(300):
    os.link(path, folder / f'{i}.evtx')
os.link(path, folder / 'two\tlines\n.evtx')
(folder / 'empty.EVTX').touch()
lines, errors = run('--summary', 'absent.evtx', folder, '--account-json', status=2)
assert len(lines) == 304 and all(line.count('\t') == 19 for line in lines)
assert lines[1].startswith('2\t0\t') and lines[-2].startswith('1\t0\t')
assert json.loads(lines[-1].split('\t')[-1]).endswith('two\tlines\n.evtx')
assert all('kind' in json.loads(error) for error in errors)
# Why a file was not read, or is damaged, stands beside the table.
_, errors = run('--summary', 'absent.evtx', folder / 'empty.EVTX', status=2)
assert b"    can't be opened" in errors and any(b'too short to be a log' in line for line in errors)
for flags in [('--summary', '--flat'), ('--json', '--summary')]:
    assert not run(*flags, path, status=2)[0]
print('recovery, provenance, raw scan, clear notices, circular order and 303 summary rows passed')
