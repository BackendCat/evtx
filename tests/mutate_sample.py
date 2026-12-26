"""Cut and flip Security_short_selected.evtx without changing the original."""

from collections import Counter
import os
from pathlib import Path
import sys

from damage import check


def sweep(log, mode, count):
    # The public sample already has nonzero slack. Require a distinct
    # diagnostic for changed live data and every shortened length.
    same = []
    records = Counter()
    free = int.from_bytes(log[4144:4148], 'little')
    for base in range(0, count, 64):
        batch = {}
        try:
            for i in range(base, min(count, base + 64)):
                fd = os.memfd_create('mutant')
                length = i if mode == 'cut' else len(log)
                batch[fd] = length
                assert os.write(fd, log[:length]) == length
                if mode == 'flip':
                    assert os.pwrite(fd, bytes([log[4096+i] ^ 1]), 4096+i) == 1
            files = {f'/proc/self/fd/{fd}': n for fd, n in batch.items()}
            accounts, bad, _ = check(files, xml=True, descriptors=tuple(batch))
            if mode == 'cut':
                assert bad == files.keys()
            for i, path in enumerate(files, base):
                rows = accounts[path]
                records[sum(x['kind'] in ('record', 'partial') for x in rows)] += 1
                if (mode == 'cut' or i < free) and all(
                    x.get('reason', 'nonzero slack') == 'nonzero slack' for x in rows
                ):
                    same.append(i)
        finally:
            for fd in batch:
                os.close(fd)
    print(mode, count, 'record counts', records, 'no new live error', same[:12], flush=True)
    assert same == ([] if mode == 'cut' else [120])


if __name__ == '__main__':
    data = Path(sys.argv[2]).read_bytes()
    assert len(data) == 69632
    sweep(data, 'cut', len(data))
    sweep(data, 'flip', 65536)
