"""Edit a healthy log in the usual ways, repair every checksum, and see what the table shows.

docs/triage.md has the same table. It says which edits leave nothing to see.
usage: edits.py EVTX samples/security.evtx
"""
import json
from pathlib import Path
from struct import pack_into, unpack_from
import subprocess
import sys
from zlib import crc32

CHUNK = 65536
program, sample = sys.argv[1:]
original = Path(sample).read_bytes()


def blocks():
    return [bytearray(original[at:at + CHUNK]) for at in range(4096, len(original), CHUNK)
            if original[at:at + 8] == b'ElfChnk\0']


def records(block):
    at, found = 512, []
    while at < unpack_from('<I', block, 48)[0]:
        size, = unpack_from('<I', block, at + 4)
        found.append((at, size))
        at += size
    return found


def cover(block, number, zero=False):
    """The record before it swallows this one, as eventlogedit does."""
    (before, a), (gone, b) = records(block)[number - 1:number + 1]
    pack_into('<I', block, before + 4, a + b)
    pack_into('<I', block, gone + b - 4, a + b)
    if zero:
        block[gone - 4:gone + b - 4] = bytes(b)


def cut(block, count, wipe=True):
    """The last records of a block, and what its tables know of them."""
    at, free = records(block)[-count][0], unpack_from('<I', block, 48)[0]
    if wipe:
        block[at:free] = bytes(free - at)
    pack_into('<I', block, 48, at)
    for link in range(128, 512, 4):
        if unpack_from('<I', block, link)[0] >= at:
            pack_into('<I', block, link, 0)


def renumber(log, inside):
    """New numbers in the record headers, and also in the events if asked."""
    number = 1
    for block in log:
        pack_into('<Q', block, 8, number)
        for at, size in records(block):
            old = bytes(block[at + 8:at + 16])
            pack_into('<Q', block, at + 8, number)
            if inside:
                # A small number can also be a length. Version 0 and the provider's name stand behind this one.
                place = block.find(old + b'\0' + 'Mi'.encode('utf-16le'), at + 24, at + size - 4)
                if place < 0:
                    place = block.index(old, at + 24, at + size - 4)
                pack_into('<Q', block, place, number)
            number += 1


def row(log):
    for block in log:
        found = records(block)
        first, last = (unpack_from('<Q', block, at + 8)[0] for at, _ in (found[0], found[-1]))
        number, = unpack_from('<Q', block, 8)
        free, = unpack_from('<I', block, 48)
        pack_into('<QQQ', block, 16, number + last - first, first, last)
        pack_into('<I', block, 44, found[-1][0])
        pack_into('<I', block, 52, crc32(block[512:free]))
        pack_into('<I', block, 124, crc32(block[:120] + block[128:512]))
    header = bytearray(original[:4096])
    pack_into('<QQQ', header, 8, 0, len(log) - 1, last + 1)
    pack_into('<H', header, 42, len(log))
    pack_into('<I', header, 120, 0)
    pack_into('<I', header, 124, crc32(header[:120]))
    Path('edited.evtx').write_bytes(header + b''.join(log))
    run = subprocess.run([program, '--summary', 'edited.evtx'], capture_output=True, text=True, timeout=30)
    names, values = (line.split('\t') for line in run.stdout.splitlines())
    table = dict(zip(names, values, strict=True))
    assert run.returncode == int(table['status'])
    return {name: int(table[name]) for name in
            ('status', 'events', 'hidden', 'gaps', 'xml_gaps', 'resets', 'first_id', 'last_id')}


def edited(change, numbers=None):
    log = blocks()
    change(log)
    if numbers:
        renumber(log, numbers == 'all')
    return row(log)


def differs(change, numbers=None, *, gone=0):
    after = edited(change, numbers)
    assert after['events'] == total - gone, after
    return {name: value for name, value in after.items() if value != healthy[name] and name != 'events'}


healthy = row(blocks())
total = healthy['events']
assert healthy == {'status': 0, 'events': total, 'hidden': 0, 'gaps': 0, 'xml_gaps': 0, 'resets': 0,
                   'first_id': 1, 'last_id': total}
one = lambda log: cover(log[1], 5)
assert differs(one) == {'status': 1, 'hidden': 1, 'gaps': 1, 'xml_gaps': 1}
assert differs(one, 'headers') == {'status': 1, 'hidden': 1, 'xml_gaps': 1}
assert differs(lambda log: cover(log[1], 5, zero=True), 'all', gone=1) == {'status': 1, 'last_id': total - 1}
for change, gone in ((lambda log: cut(log[1], 3), 3), (lambda log: log.pop(2), len(records(blocks()[2])))):
    assert differs(change, gone=gone) == {'status': 1, 'gaps': 1, 'xml_gaps': 1}
    assert differs(change, 'headers', gone=gone) == {'xml_gaps': 1}
    assert differs(change, 'all', gone=gone) == {'last_id': total - gone}
start = len(records(blocks()[0]))
assert differs(lambda log: log.pop(0), gone=start) == {'first_id': start + 1}
assert differs(lambda log: log.pop(0), 'headers', gone=start) == {'first_id': start + 1}
assert differs(lambda log: log.pop(0), 'all', gone=start) == {'last_id': total - start}
end = len(records(blocks()[-1]))
assert differs(lambda log: cut(log[-1], 3), gone=3) == {'last_id': total - 3}
# If their bytes stay, --recover finds them, with numbers above the last one.
assert differs(lambda log: cut(log[-1], 3, wipe=False), gone=3) == {'last_id': total - 3}
run = subprocess.run([program, '--recover', '--flat', 'edited.evtx'], capture_output=True, text=True, timeout=30)
assert run.returncode == 0 and run.stdout.endswith('\n')
events = list(map(json.loads, run.stdout.splitlines()))
assert events.pop() == {'__end': 'evtx', 'records': total, 'status': 0}
assert [(e['EventRecordID'], e.get('__source')) for e in events] == [
    (str(i), 'slack' if i > total - 3 else None) for i in range(1, total + 1)]
assert differs(lambda log: log.pop(), gone=end) == {'last_id': total - end}
print(f'15 edits of a log with {total} events, {start} of them in the first block and {end} in the last')
