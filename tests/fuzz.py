"""Random damage to real logs, with the checksums repaired, so that the decoder gets to see it.

usage: fuzz.py EVTX SAMPLES [ROUNDS [SEED [EVTX_DUMP]]]. Run in a private directory.
Whatever happens, the account has to cover the file, the status has to be 0 or 1, and
an event that evtx_dump still finds may be missing here only with status 1.
"""

from pathlib import Path
import random
from struct import pack_into, unpack_from
import subprocess
import sys

from damage import check
import fixture as fx

SMALL = ['Security_short_selected', 'post-Security', 'new-user-security', 'issue_201', 'types',
         'sample-with-irregular-bool-values', 'MSExchange_Management_wec', 'system']


def mutate(rng, log):
    data = bytearray(log)
    chunks = [at for at in range(4096, len(data) - 65535, 65536) if data[at:at + 8] == b'ElfChnk\0']
    # A few chunks are enough, and faster.
    start = rng.choice(chunks)
    data = data[:4096] + data[start:start + 2 * 65536]
    pack_into('<H', data, 42, (len(data) - 4096) // 65536)
    pack_into('<Q', data, 8, 0)
    pack_into('<Q', data, 16, (len(data) - 4096) // 65536 - 1)
    free, = unpack_from('<I', data, 4096 + 48)
    for _ in range(rng.choice([1, 1, 2, 5, 20])):
        at = 4096 + rng.randrange(512, max(free, 513))
        way = rng.randrange(6)
        if way == 0:
            data[at] ^= 1 << rng.randrange(8)
        elif way == 1:
            data[at] = rng.choice([0, 1, 4, 5, 6, 12, 13, 14, 15, 33, 65, 127, 128, 129, 255])
        elif way == 2:
            n = rng.randrange(1, 40)
            data[at:at + n] = bytes(n)
        elif way == 3:
            other, n = 4096 + rng.randrange(512, max(free, 513)), rng.randrange(1, 200)
            data[at:at + n] = data[other:other + n][:len(data) - at]
        elif way == 4 and at + 4 < len(data):
            pack_into('<I', data, at, rng.choice([0, 512, free, 65535, 0xffffffff, at - 4096]))
        elif way == 5 and at + 2 < len(data):
            pack_into('<H', data, at, rng.choice([0, 1, 0xd800, 0xffff, 0x7fff]))
    del data[4096 + (len(data) - 4096) // 65536 * 65536:]
    pack_into('<I', data, 124, fx.crc32(data[:120]))
    for at in range(4096, len(data), 65536):
        if data[at:at + 8] == b'ElfChnk\0' and 512 <= unpack_from('<I', data, at + 48)[0] <= 65536:
            data[at:at + 65536] = fx.checksums(data[at:at + 65536])
    return data


def main(program, samples, rounds=2000, seed=1, reference=None):
    rng = random.Random(int(seed))
    logs = [next(Path(samples).rglob(name + '.evtx')).read_bytes() for name in SMALL]
    whole = fewer = 0
    for number in range(int(rounds)):
        data = mutate(rng, rng.choice(logs))
        Path('fuzz.evtx').write_bytes(data)
        try:
            account, bad, events = check({'fuzz.evtx': len(data)}, xml=rng.random() < 0.3)
            screen = subprocess.run([program, 'fuzz.evtx'], capture_output=True, timeout=30)
            # The screen has no event as XML, so it can't lose one to a name that XML forbids.
            damage = {row['reason'] for row in account['fuzz.evtx'] if row.get('damage')}
            assert screen.returncode == bool(damage - {'name not printable as XML'}), (screen.returncode, damage)
            whole += not bad
            if reference:
                child = subprocess.run([reference, '-o', 'jsonl', 'fuzz.evtx'], capture_output=True, timeout=30)
                there = len(child.stdout.splitlines())
                fewer += there > len(events)
                assert bad or there <= len(events), (there, len(events))
        except BaseException:
            Path('failed.evtx').write_bytes(data)
            print('round', number, 'of seed', seed, 'is in failed.evtx', flush=True)
            raise
    print(rounds, 'changed logs,', whole, 'without damage')
    if reference:
        print(fewer, 'where evtx_dump has more events')


if __name__ == '__main__':
    main(*sys.argv[1:])
