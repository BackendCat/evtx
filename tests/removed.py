"""Hide one event as the eventlogedit tools do, and see who notices.

The event before it is made longer, so that it covers the removed one. Then
the numbers of the later events, the headers and all checksums are repaired.
usage: removed.py EVTX SAMPLE NUMBER OUTPUT [OTHER PROGRAM...]
"""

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
    # What this program says names the place where the hidden event begins.
    account = subprocess.run([program, '--account', output], capture_output=True, text=True)
    lines = [line for line in account.stderr.splitlines() if 'DAMAGE' in line]
    print('\n'.join(lines))
    assert account.returncode == 1 and len(lines) == 1
    start, end = map(int, lines[0].split('[')[1].split(')')[0].split(','))
    assert start < place < end and 'bytes after end token' in lines[0]
    for other in others:
        run = subprocess.run([other, output], capture_output=True, text=True)
        print(Path(other).name, 'status', run.returncode, 'stderr', repr(run.stderr[:200]))
