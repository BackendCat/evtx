"""Hide events as the eventlogedit tools do, and see who notices.

The event before it is made longer, so that it covers the removed one. Then
the numbers of the later events, the headers and all checksums are repaired.
usage: removed.py EVTX SAMPLE NUMBER OUTPUT [OTHER PROGRAM...]
"""

import json
from pathlib import Path
from struct import pack_into, unpack_from
import subprocess
import sys
from zlib import crc32


def hide(log, number):
    """Hides the event with this position (from 1) in the first chunk."""
    c = memoryview(log)[4096:4096 + 65536]
    free, = unpack_from('<I', c, 48)
    at, records = 512, []
    while at < free:
        size, = unpack_from('<I', c, at + 4)
        records.append((at, size))
        at += size
    (before, a), (gone, b) = records[number - 2:number]
    pack_into('<I', c, before + 4, a + b)
    pack_into('<I', c, gone + b - 4, a + b)
    for at, _ in records[number:]:
        n, = unpack_from('<Q', c, at + 8)
        pack_into('<Q', c, at + 8, n - 1)
    for place in (16, 32):
        n, = unpack_from('<Q', c, place)
        pack_into('<Q', c, place, n - 1)
    if number == len(records):
        pack_into('<I', c, 44, before)
    pack_into('<I', c, 52, crc32(c[512:free]))
    pack_into('<I', c, 124, crc32(bytes(c[:120]) + bytes(c[128:512])))
    n, = unpack_from('<Q', log, 24)
    pack_into('<Q', log, 24, n - 1)
    pack_into('<I', log, 124, crc32(log[:120]))
    return 4096 + gone


if __name__ == '__main__':
    program, sample, number, output, *others = sys.argv[1:]
    data = bytearray(Path(sample).read_bytes())
    place = hide(data, int(number))
    Path(output).write_bytes(data)
    # The account names the place, and the output has the hidden event as it was before.
    read = lambda file: subprocess.run([program, '--jsonl', '--account-json', file], capture_output=True, text=True)
    before, after = read(sample), read(output)
    lines = [json.loads(line) for line in after.stderr.splitlines() if '"damage":true' in line]
    print(*lines, sep='\n')
    assert after.returncode == 1
    assert [line['reason'] for line in lines] == ['bytes after end token', 'event hidden behind another']
    assert lines[0]['end'] == lines[1]['start'] == lines[1]['at'] == str(place)
    event = lambda run: [e for e in map(json.loads, run.stdout.splitlines()) if e['offset'] == str(place)]
    (old,), (found,) = event(before), event(after)
    assert found == old | {'file': output, 'hidden': True, 'source': 'covered'}
    for other in others:
        run = subprocess.run([other, output], capture_output=True, text=True)
        print(Path(other).name, 'status', run.returncode, 'stderr', repr(run.stderr[:200]))
