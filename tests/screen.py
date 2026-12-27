"""The first screen, folders, status, and names and texts that attack a terminal."""

import json
import os
import re
from pathlib import Path
from struct import pack, pack_into
import subprocess
import sys
import unicodedata

import fixture as fx
from values import log, wide

PROGRAM = str(Path(sys.argv[1]).resolve())


def run(*arguments, status=0, **more):
    child = subprocess.run([PROGRAM, *arguments], capture_output=True, timeout=30, **more)
    assert child.returncode == status, (arguments, child.returncode, child.stderr[-500:])
    return child.stdout.decode(), child.stderr.decode()


def header(log, at, form, value):
    pack_into(form, log, at, value)
    pack_into('<I', log, 124, fx.crc32(log[:120]))
    return log


def folders():
    short, errors = run(*(['absent.evtx'] * 30), status=2)
    assert not errors and '20 more files. Use --account for details' in short
    good = bytes(fx.header() + fx.chunk())
    top = Path('logs')
    (top / 'below').mkdir(parents=True)
    (top / 'a.evtx').write_bytes(good)
    (top / 'below' / 'B.EVTX').write_bytes(good)
    (top / 'notes.txt').write_text('no log')
    (top / 'below' / 'round').symlink_to('..')
    screen, account = run('logs', status=2)
    assert '4 events in 2 files' in screen and 'Scan incomplete' in screen and not account
    assert 'No damage' not in screen
    out, _ = run('--flat', 'logs', status=2)
    assert json.loads(out.splitlines()[-1]) == {'__end': 'evtx', 'records': 4, 'status': 2}
    run('--summary', 'logs', status=2)
    out, account = run('--jsonl', '--account-json', 'logs', status=2)
    assert len(out.splitlines()) == 4
    errors = [r for r in map(json.loads, account.splitlines()) if r['kind'] == 'error']
    assert errors == [{'file': 'logs/below/round', 'kind': 'error',
                       'at': '0', 'reason': 'folder link skipped'}], errors
    out, account = run('--summary', '--account', 'logs', status=2)
    assert [line.split('\t')[0] for line in out.splitlines()[1:]] == ['0', '0']
    assert '"logs/below/round" error at 0 folder link skipped' in account.splitlines()
    (top / 'below' / 'round').unlink()
    assert 'proof that nobody touched' in run('logs')[0]
    # A link to a folder is no file with another name.
    assert '1 file was skipped' in screen and '1 link to a folder was not followed' in screen
    assert 'link and can' not in screen
    assert 'evtx --flat logs\n' in screen
    # The same call without folders, and the events themselves.
    assert len(run('--jsonl', 'logs')[0].splitlines()) == 4
    assert '4 events in 2 files' in run('--flat', 'logs')[1]
    # The suffix can be the whole name.
    dot = top / 'below' / '.EvTx'
    dot.touch()
    out, _ = run('--flat', top, status=1)
    assert json.loads(out.splitlines()[-1]) == {'__end': 'evtx', 'records': 4, 'status': 1}
    assert str(dot) in run('--summary', top, status=1)[0]
    dot.unlink()
    # Without metadata even a name with no extension can hide a folder.
    unresolved = top / 'more'
    unresolved.symlink_to('missing')
    out, account = run('--flat', '--account-json', top, status=2)
    assert json.loads(out.splitlines()[-1]) == {'__end': 'evtx', 'records': 4, 'status': 2}
    assert any(row['file'] == str(unresolved) and row.get('reason') == 'cannot stat file'
               for row in map(json.loads, account.splitlines()))
    unresolved.unlink()
    (top / 'below' / 'cut.evtx').write_bytes(good[:-1])
    screen, _ = run('logs', status=1)
    assert 'DAMAGE in 1 file' in screen and 'the end is missing' in screen
    (top / 'empty').mkdir()
    assert "no file here ends in .evtx" in run('logs/empty', status=2)[0]
    (top / 'folder.evtx').symlink_to('below')
    (top / 'other.evtx').symlink_to('below/B.EVTX')
    (top / 'below' / 'round').symlink_to('..')
    screen, _ = run('logs', status=2)
    assert '2 links to folders were not followed' in screen
    assert 'DAMAGE in 1 file' in screen
    (top / 'below' / 'round').unlink()
    assert 'DAMAGE in 1 file' in run(top / 'folder.evtx', status=1)[0]
    (top / 'folder.evtx').unlink()
    assert '1 file is a link and can lie outside' in screen
    (top / 'gone.evtx').symlink_to('nowhere')
    screen, _ = run('logs', status=2)
    assert 'NOT READ' in screen and 'DAMAGE in 1 file' in screen
    if os.getuid() != 0:
        closed = top / 'closed'
        closed.mkdir()
        closed.chmod(0)
        assert "the folder can't be read" in run('logs', status=2)[0]
        closed.rmdir()


def old_header():
    """A header behind its records is a note only. One ahead of them is damage."""
    dirty = header(fx.header(2) + fx.chunk() + fx.chunk(3), 120, '<I', 1)
    behind = header(header(dirty.copy(), 42, '<H', 1), 24, '<Q', 3)
    header(behind, 16, '<Q', 0)
    Path('old.evtx').write_bytes(behind)
    screen, account = run('--account', 'old.evtx')
    assert 'No damage' in screen and '4 events' in screen
    for reason in ('dirty file header', 'chunk beyond declared count', 'next record ID is behind'):
        assert reason in account
    # Without the flag: Windows wrote it when it began the last block. Any
    # other number contradicts the flag.
    begun = header(fx.header(2) + fx.chunk() + fx.chunk(3), 24, '<Q', 3)
    Path('begun.evtx').write_bytes(begun)
    screen, account = run('--account', 'begun.evtx')
    assert 'No damage' in screen and 'next record ID is behind' in account
    Path('later.evtx').write_bytes(header(begun, 24, '<Q', 4))
    assert 'says that the log was closed' in run('later.evtx', status=1)[0]
    Path('ahead.evtx').write_bytes(header(dirty.copy(), 24, '<Q', 9))
    assert 'the newest ones are missing' in run('ahead.evtx', status=1)[0]
    # The newest chunk in front of the oldest, once, as in a log that went round.
    turned = header(fx.header(3) + fx.chunk(5) + fx.chunk(1) + fx.chunk(3), 120, '<I', 1)
    Path('round.evtx').write_bytes(turned)
    assert 'went round' in run('round.evtx')[0]
    # The oldest slot and the count can both be stale. The last block
    # bridges 2 to 5, but not 2 to 7.
    for newest, status in [(5, 0), (7, 1)]:
        for count, tail in [(2, b''), (3, b''), (3, bytes(65536))]:
            data = fx.header(count) + fx.chunk(newest) + fx.chunk(1) + fx.chunk(3) + tail
            Path('round.evtx').write_bytes(header(data, 120, '<I', 1))
            _, account = run('--account', 'round.evtx', status=status)
            assert ('broken circular sequence' in account) == bool(status)
    # An unallocated slot beyond the declared count breaks adjacency,
    # unlike an empty chunk. The last occupied slot can still meet the first.
    for start, status in [(fx.chunk(), 0), (fx.chunk(7) + fx.chunk(), 0), (fx.chunk(9) + fx.chunk(), 1)]:
        data = fx.header(1) + start + bytes(65536) + fx.chunk(5)
        Path('round.evtx').write_bytes(header(data, 120, '<I', 1))
        _, account = run('--account', 'round.evtx', status=status)
        assert 'chunk out of sequence' not in account
        assert ('broken circular sequence' in account) == bool(status)
    # A bad signature can hide the very records that would close the ring.
    bad = fx.chunk(3)
    bad[0] = 0
    pair = fx.chunk(5) + fx.chunk(1)
    for blocks in (bad + pair, pair + bad, pair + bytes(65536)):
        data = header(fx.header(3) + blocks, 120, '<I', 1)
        Path('round.evtx').write_bytes(data)
        _, account = run('--account', 'round.evtx', status=1)
        assert 'broken circular sequence' not in account
    # A closed header tells us where the oldest block is, but a damaged
    # slot on either side of the physical boundary still hides its numbers.
    for first, blocks in [(2, bad + pair), (1, pair + bad)]:
        data = header(fx.header(3) + blocks, 8, '<Q', first)
        header(data, 16, '<Q', first - 1)
        Path('round.evtx').write_bytes(data)
        _, account = run('--account', 'round.evtx', status=1)
        assert 'chunk signature' in account and 'broken circular sequence' not in account
    twice = header(fx.header(3) + fx.chunk(5) + fx.chunk(3) + fx.chunk(1), 120, '<I', 1)
    Path('twice.evtx').write_bytes(twice)
    assert 'the event numbers jump' in run('twice.evtx', status=1)[0]
    # A repaired value must not hide what is wrong behind it.
    both = log(1, b'a\0\0\xd8b\0')
    size = int.from_bytes(both[4612:4616], 'little')
    Path('repair.evtx').write_bytes(both)
    assert 'surrogate' in run('repair.evtx')[0]
    assert '"__partial":"true"' in run('--flat', 'repair.evtx')[0]
    chunk = both[4096:]
    longer = chunk[512:512 + size - 4] + b'\1' * 32
    longer += pack('<I', size + 32)
    pack_into('<I', longer, 4, size + 32)
    chunk[512:512 + len(longer)] = longer
    pack_into('<I', chunk, 48, 512 + size + 32)
    Path('hidden.evtx').write_bytes(both[:4096] + fx.checksums(chunk))
    assert 'hidden bytes' in run('hidden.evtx', status=1)[0]


def unused():
    """Whole records behind the free offset are counted, and are no damage."""
    block = fx.chunk()
    free = int.from_bytes(block[48:52], 'little')
    records = bytes(block[512:free])
    block[free + 3:free + 3 + len(records)] = records
    Path('unused.evtx').write_bytes(fx.header() + block)
    screen, account = run('--account-json', 'unused.evtx')
    assert '2 events in 1 file' in screen and '2 old records are there' in screen
    row = [json.loads(line) for line in account.splitlines() if '"unused"' in line]
    assert [(r['start'], r['end']) for r in row] == [(str(4096 + free), '69632')]


def steers(text):
    return [c for c in text if c != '\n' and (unicodedata.category(c) == 'Cc'
            or c == '\u061c' or '\u200e' <= c <= '\u200f' or '\u2028' <= c <= '\u202e' or '\u2066' <= c <= '\u2069')]


def terminal():
    """All characters of the first plane go through, and none steers the screen."""
    points = [c for c in range(65536) if not 0xd800 <= c < 0xe000]
    for first in range(0, len(points), 9000):
        part = ''.join(map(chr, points[first:first + 9000]))
        name = 'x\x1b[31m\x9b2J\u202egpj $(id) `id`.evtx'
        Path(name).write_bytes(log(1, wide(part)))
        shown = ''.join(f'[U+{ord(c):04X}]' if c in '\ufffe\uffff' or c < ' ' and c not in '\t\n\r'
                        else c for c in part)
        out, _ = run('--jsonl', name)
        assert not steers(out)
        event = json.loads(out)
        assert event['file'] == name
        assert event['tree']['children'][0]['children'] == [part]
        assert 'partial' not in event
        flat, end = run('--flat', name)[0].splitlines()
        assert not steers(flat)
        assert json.loads(flat)['Value'] == part
        assert '__partial' not in json.loads(flat)
        assert json.loads(end) == {'__end': 'evtx', 'records': 1, 'status': 0}
        out, _ = run('--xml', name)
        assert not steers(out)
        import xml.etree.ElementTree as ET
        assert ET.fromstring(out.replace('<!-- partial -->', ''))[0].text == shown
        out, account = run('--account', name)
        assert not steers(out) and not steers(account)
        # No command to paste is made from such a name.
        assert 'evtx --flat FILE...\n' in out
    _, message = run('--\x9b2J', status=2)
    assert not steers(message)


def calls():
    module = (Path(__file__).resolve().parents[1] / 'MODULE.bazel').read_text()
    version = re.search(r'version = "(.*)"', module)[1]
    assert run('--version')[0] == f'evtx {version}\n'
    assert 'usage' in run(status=2)[1]
    assert 'only one of' in run('--xml', '--flat', 'x', status=2)[1]
    Path('-x.evtx').write_bytes(fx.header() + fx.chunk())
    for file in ('events.jsonl', 'account.txt'):
        Path(file).write_bytes(fx.header() + fx.chunk())
        shown = run(file)[0]
        assert '>' not in shown
        assert 'No damage' not in run(file, 'absent', status=2)[0]
    assert 'evtx --flat -- -x.evtx\n' in run('--', '-x.evtx')[0]


if __name__ == '__main__':
    folders()
    old_header()
    unused()
    terminal()
    calls()
    print('first screen, folders, old headers and terminal checks passed')
