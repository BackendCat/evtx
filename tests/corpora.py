#!/usr/bin/env python3
"""Reads whole public collections and counts what is refused. usage: corpora.py EVTX EVTX_DUMP FOLDER|TGZ...

Compares the number of events with evtx_dump, without the hidden ones that only
this program reads. Archives are read file by file, so that a gigabyte of logs takes the space of the largest one.
"""

from collections import Counter
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile


def logs(source):
    if source.is_dir():
        for path in sorted(source.rglob('*')):
            if path.suffix.lower() == '.evtx' and path.is_file():
                yield path.name, path
        return
    with tarfile.open(source) as archive, tempfile.TemporaryDirectory() as work:
        for member in archive:
            if member.isfile() and member.name.lower().endswith('.evtx'):
                path = Path(work, 'log.evtx')
                with archive.extractfile(member) as src, path.open('wb') as dst:
                    shutil.copyfileobj(src, dst)
                assert path.stat().st_size == member.size
                yield Path(member.name).name, path


def count(command):
    with tempfile.TemporaryFile() as account, subprocess.Popen(
            command, stdout=subprocess.PIPE, stderr=account) as child:
        lines = sum(1 for _ in child.stdout)
        status = child.wait(timeout=300)
        account.seek(0)
        if '--account-json' in command:
            faults = [row for row in map(json.loads, account) if 'reason' in row]
            reasons = {(row.get('damage', False), row['reason']) for row in faults}
            # evtx_dump doesn't look behind an event.
            lines -= sum(row['reason'] == 'event hidden behind another' and row['kind'] == 'partial' for row in faults)
            assert status == int(any(flag for flag, _ in reasons)), (command, status, reasons)
        else:
            reasons = set()
            assert status in (0, 3), (command, status)
        return lines, status, reasons


def main(program, reference, *sources):
    differ = False
    for source in map(Path, sources):
        statuses, damage, notes, other = Counter(), Counter(), Counter(), []
        files = events = size = 0
        for name, path in logs(source):
            ours, status, reasons = count([program, '--jsonl', '--account-json', '--', path])
            theirs, rc, _ = count([reference, '-t', '1', '-o', 'jsonl', path])
            files += 1
            size += path.stat().st_size
            statuses[status] += 1
            for broken, reason in reasons:
                (damage if broken else notes)[reason] += 1
            events += ours
            if ours != theirs:
                other.append((name, ours, theirs, rc))
        print(f'{source.name}: {files} files, {size >> 20} MiB, {events} events, status {dict(statuses)}')
        print('  damage in files:', dict(damage.most_common()))
        print('  notes in files:', dict(notes.most_common()))
        print('  different count from evtx_dump (name, here, there, its status):', other)
        differ |= bool(other) or not events
    sys.exit(differ)


if __name__ == '__main__':
    main(*sys.argv[1:])
