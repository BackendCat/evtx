"""Run the real CLI on hostile logs. Use a fresh private working directory."""

from collections import Counter, defaultdict
import json
from pathlib import Path
from struct import pack, pack_into, unpack_from
import subprocess
import sys
import xml.etree.ElementTree as ET

import fixture as fx


PROGRAM = str(Path(sys.argv[1]).resolve())
BLOCK = fx.chunk()
LOG = fx.header() + BLOCK
LAST = unpack_from('<I', BLOCK, 44)[0]
FREE = unpack_from('<I', BLOCK, 48)[0]


def check(files, xml=False, descriptors=()):
    args = [PROGRAM, '--account-json', '--xml' if xml else '--jsonl', '--', *files]
    child = subprocess.run(args, capture_output=True, pass_fds=descriptors, timeout=30)
    assert child.returncode in (0, 1), (child.returncode, child.stderr[-300:])
    accounts = defaultdict(list)
    ends = Counter()
    records = []
    bad = set()
    for data in child.stderr.splitlines():
        row = json.loads(data)
        path = row['file']
        accounts[path].append(row)
        if row.get('damage'):
            bad.add(path)
            assert row['kind'] in ('error', 'unreadable', 'partial') or row.get('source') == 'covered', row
        if row['kind'] in ('error', 'unreadable', 'unused', 'partial', 'info'):
            assert row['reason'] and 0 <= int(row['at']) <= files[path], row
        if 'start' in row:
            assert ends[path] == int(row['start']) < int(row['end']), row
            ends[path] = int(row['end'])
            if row['kind'] in ('record', 'partial'):
                records.append((path, row['start'], row['id'], row['kind'] == 'partial'))
    assert bool(child.returncode) == bool(bad), bad
    assert accounts.keys() == files.keys()
    assert all(ends[path] == size for path, size in files.items())
    lines = child.stdout.splitlines()
    assert len(lines) == len(records)
    if xml:
        assert [b'<!-- partial -->' in line[:48] for line in lines] == [r[3] for r in records]
        return accounts, bad, [ET.fromstring(line) for line in lines]
    events = [json.loads(line) for line in lines]
    assert records == [(r['file'], r['offset'], r['id'], r.get('partial', False)) for r in events]
    return accounts, bad, [r['tree'] for r in events]


def one(data, reason=None, xml=False, note=False):
    """Reads one log. The reason has to be there, as damage or as a note."""
    name = 'hostile"\npath.evtx'
    Path(name).write_bytes(data)
    account, bad, trees = check({name:len(data)}, xml)
    reasons = [x['reason'] for x in account[name] if 'reason' in x and (note or x.get('damage'))]
    assert not (note and bad), account[name]
    if reason:
        assert any(reason in s for s in reasons), (reason, reasons)
    else:
        assert not bad, reasons
    return trees


def change(at, data):
    block = BLOCK.copy()
    block[at:at+len(data)] = data
    return fx.header() + fx.checksums(block)


def cases():
    assert one(LOG)[0]['children'] == [fx.TEXT]
    assert one(LOG, xml=True)[0].text == fx.TEXT
    assert len(one(fx.header(2) + BLOCK + fx.chunk(3))) == 4
    assert len(one(fx.header(2) + fx.chunk(3) + BLOCK, 'out of sequence')) == 4
    assert len(one(LOG[:-1], 'short chunk')) == 2
    assert len(one(LOG[:4096 + LAST], 'short chunk')) == 1
    assert len(one(LOG + b'junk', 'short chunk')) == 2
    assert len(one(change(512+4, bytes(4)), 'record size')) == 1
    damaged = LOG.copy()
    damaged[4096+52] ^= 1
    one(damaged, 'chunk header CRC')
    one(damaged, 'record data CRC')
    damaged = LOG.copy()
    damaged[4096+40] ^= 1
    damaged[4096+LAST+46] = ord('n')
    path = Path('size-and-data.evtx')
    for disabled in (False, True):
        if disabled:
            damaged[120] |= 4
            damaged[4096+120] |= 4
        path.write_bytes(damaged)
        accounts, _, trees = check({str(path): len(damaged)})
        assert trees[1]['children'] == ['nk']
        reasons = {(r.get('reason'), r.get('at')) for r in accounts[str(path)] if r.get('damage')}
        assert ('chunk header size', '4136') in reasons
        assert (('record data CRC', '4148') in reasons) == (not disabled), reasons
    assert len(one(change(LAST-4, bytes(4)), 'size copy')) == 2
    assert len(one(change(LAST-4, pack('<I', 47)), 'size copy')) == 1
    assert len(one(change(LAST+34, pack('<I', LAST+28)), 'template cycle')) == 1
    assert len(one(change(LAST+34, b'\xff'*4), 'template offset')) == 1
    assert len(one(change(fx.TEMPLATE, pack('<I',fx.TEMPLATE)), 'table cycle', note=True)) == 2
    assert len(one(change(fx.NAME, pack('<I',fx.NAME)), 'table cycle', note=True)) == 2
    assert len(one(change(fx.NAME+8, b'<\0'), 'XML name')) == 0
    assert len(one(change(LAST+46, b'\0\xd8'), 'surrogate', note=True)) == 2
    # A single alignment byte can be arbitrary. Extending the same record
    # by eight zeros is damage even with correct lengths and checksums.
    assert len(one(change(FREE-5, b'X'))) == 2
    block = BLOCK.copy()
    block[FREE-4:FREE+4] = bytes(8)
    pack_into('<I', block, LAST+4, FREE+8-LAST)
    pack_into('<I', block, FREE+4, FREE+8-LAST)
    pack_into('<I', block, 48, FREE+8)
    assert len(one(fx.header() + fx.checksums(block), 'bytes after end token')) == 2
    assert len(one(change(FREE, b'*'), 'nonzero slack', note=True)) == 2
    for i, size in [(8,8), (16,8), (24,8), (32,8), (40,4), (44,4), (48,4),
                    (128,4), (384,4), (516,4), (520,8), (fx.NAME+6,2),
                    (fx.TEMPLATE+20,4), (LAST+38,4), (LAST+42,2)]:
        # Tables at 128 and 384 are checked for diagnostics but not used for lookup.
        one(change(i, b'\xff'*size), ' ', note=i in (128, 384))
    for i, size in [(8,8), (16,8), (24,8), (32,4), (36,4), (40,2), (42,2)]:
        log = LOG.copy()
        log[i:i+size] = b'\xff'*size
        one(log, 'header sizes' if i in (32,36,40) else 'CRC')
    print('directed checks passed', flush=True)


def exhaustive():
    # Reuse the same paths. A sparse suffix keeps disk writes small.
    for mode, limit in [('cut',len(LOG)), ('flip',len(BLOCK))]:
        clean = []
        for first in range(0,limit,128):
            sizes = {}
            for i in range(first,min(limit,first+128)):
                path = f'mutant-{i%128}.evtx'
                with open(path,'wb') as output:
                    length = i if mode=='cut' else len(LOG)
                    output.write(LOG[:min(4096+FREE,length)])
                    output.truncate(length)
                    if mode == 'flip':
                        output.seek(4096+i)
                        output.write(bytes([BLOCK[i]^1]))
                sizes[path] = length
            accounts, bad, _ = check(sizes)
            for i, p in enumerate(sizes, first):
                # A changed byte behind the last record is no damage, but it is told.
                told = any('reason' in x for x in accounts[p])
                flags = 120 <= i < 124
                assert (p in bad) == told or mode == 'flip' and (i >= FREE or flags)
                if not told:
                    clean.append(i)
        print(mode, limit, 'without error', len(clean), clean[:10], flush=True)
        # Chunk flag bit 0 is outside the CRC and both states occur.
        assert clean == ([] if mode=='cut' else [120])


if __name__ == '__main__':
    cases()
    if '--all' in sys.argv:
        exhaustive()
