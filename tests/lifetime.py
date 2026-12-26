"""Repeated reads of saved copies. Usage: lifetime.py EVTX [STEPS [SEED]]."""
import json
from pathlib import Path
import random
import subprocess
import sys
from tempfile import TemporaryDirectory

import fixture


def history(program, steps, seed, work):
    rng = random.Random(seed)
    paths = [work / name for name in ('events.jsonl', 'account.txt', 'old log.evtx', 'copy')]
    # Nodes can have more than one name. Each holds bytes, status and expected text.
    model = {}
    for step in range(steps):
        path, other = rng.sample(paths, 2)
        op = rng.choice(['new', 'new', 'truncate', 'empty', 'copy', 'link', 'move', 'remove'])
        if op == 'new':
            value = f'{seed}/{step}\x01'
            data = bytes(fixture.header() + fixture.chunk(value=value.encode('utf-16le')))
            path.write_bytes(data)
            model.setdefault(path, [])[:] = [data, 0, [fixture.TEXT, value]]
        elif op in ('truncate', 'empty') and path in model:
            data = model[path][0][:rng.randrange(1, 4096) if op == 'truncate' else 0]
            path.write_bytes(data)
            model[path][:] = [data, 1, []]
        elif op in ('move', 'link', 'copy') and other in model:
            path.unlink(missing_ok=True)
            if op == 'move':
                other.rename(path)
                model[path] = model.pop(other)
            elif op == 'link':
                path.hardlink_to(other)
                model[path] = model[other]
            else:
                path.write_bytes(model[other][0])
                model[path] = model[other].copy()
        elif op == 'remove':
            path.unlink(missing_ok=True)
            model.pop(path, None)
        selected = rng.choices(paths, k=rng.randint(1, 5))
        wanted, status = [], 0
        for item in selected:
            _, code, records = model.get(item, (None, 2, []))
            status = max(status, code)
            wanted.extend((str(item), text) for text in records)
        cmd = [program, '--jsonl', '--account-json', '--', *selected]
        result = subprocess.run(cmd, capture_output=True, timeout=10)
        assert result.returncode == status, (seed, step, result)
        events = [(row['file'], row['tree']['children'][0]) for row in map(json.loads, result.stdout.splitlines())]
        assert events == wanted, (seed, step, events, wanted)
        observed = [row['file'] for row in map(json.loads, result.stderr.splitlines())
                    if row.get('kind') == 'record']
        assert observed == [file for file, _ in wanted]
        assert set(work.iterdir()) == model.keys()
        for item, (data, _, _) in model.items():
            assert item.read_bytes() == data, (seed, step, item)
    print(steps, 'changes and reads passed with seed', seed)


if __name__ == '__main__':
    with TemporaryDirectory() as directory:
        history(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 300,
                int(sys.argv[3]) if len(sys.argv) > 3 else 1, Path(directory))
