"""Logs that an attacker wrote to cost time or space. Run like damage.py in a private directory."""

import json
import os
import resource
from struct import pack, pack_into, unpack_from
import subprocess
import time
from tempfile import TemporaryFile

from damage import PROGRAM
import fixture as fx
from values import element, inline, ref


def repeat(first, content, value):
    """A chunk full of small records that share one template with this content."""
    name = inline('Event', fx.NAME - 4)
    body = fx.FRAGMENT + element(name, content) + b'\0'
    definition = pack('<II12xI', 0, 1, len(body)) + body
    records = [fx.record(first, definition, 132, b'a')]
    size = 512 + len(records[0])
    while True:
        item = fx.record(first + len(records), b'', 132, value)
        if size + len(item) > 65536:
            break
        records.append(item)
        size += len(item)
    block = bytearray(65536)
    last = first + len(records) - 1
    pack_into('<8sQQQQIII', block, 0, b'ElfChnk', first, last, first, last,
              128, size - len(records[-1]), size)
    block[512:size] = b''.join(records)
    return fx.checksums(block), len(records)


# Where the content of the outer element begins, behind its own name.
INSIDE = fx.NAME + len(inline('Event', 0)) - 4 + 1 + 7


def bomb(first=1):
    """Each record repeats 20000 bytes of the one template 90 times."""
    text = 'x' * 10000
    many = element(inline('Value', INSIDE), ref() + pack('<BBH', 5, 1, len(text)) + text.encode('utf-16le'))
    return repeat(first, many, b'a' * 90)


def small_output():
    chunks, first = [], 1
    for _ in range(4):
        block, count = bomb(first)
        chunks.append(block)
        first += count
    head = fx.header(len(chunks))
    pack_into('<Q', head, 24, first)
    pack_into('<I', head, 124, fx.crc32(head[:120]))
    data = head + b''.join(chunks)
    with open('bomb.evtx', 'wb') as output:
        output.write(data)
    start = time.monotonic()
    # A regression here used to fill 1.1 GB. Count it without keeping it.
    with TemporaryFile() as account, subprocess.Popen(
        [PROGRAM, '--jsonl', '--account-json', 'bomb.evtx'], stdout=subprocess.PIPE, stderr=account
    ) as child:
        size = sum(map(len, child.stdout))
        status = child.wait(timeout=60)
        account.seek(0)
        assert size < 100 * len(data) and status == 1
        assert account.read().count(b'expansion budget of the chunk') > 1000
    print(len(data), 'bytes in,', size, 'out,', round(time.monotonic() - start, 2), 's')


def record_tokens():
    # Four records spend about 6.8 MiB of the 8 MiB shared byte budget.
    # The next record needs little space, but more than 65536 steps.
    def template(shift, text):
        name = inline('Event', fx.NAME - 4 + shift)
        child = element(inline('Y', INSIDE + shift), ref() + text)
        body = fx.FRAGMENT + element(name, child) + b'\0'
        return pack('<II12xI', 0, 1, len(body)) + body

    large = template(0, pack('<BBH', 5, 1, 5000) + b'x\0' * 5000)
    records = b''.join(fx.record(i, large if i == 1 else b'', 132, b'a' * 170) for i in range(1, 5))
    for prefix, last in [(b'', 1), (records, 5)]:
        record = bytearray(fx.record(last, template(len(prefix), b''), 132, b'a' * 24000))
        pack_into('<I', record, 34, fx.TEMPLATE + len(prefix))
        block = bytearray(65536)
        start = 512 + len(prefix)
        end = start + len(record)
        pack_into('<8sQQQQIII', block, 0, b'ElfChnk', 1, last, 1, last, 128, start, end)
        block[512:end] = prefix + record
        head = fx.header()
        pack_into('<Q', head, 24, last + 1)
        pack_into('<I', head, 124, fx.crc32(head[:120]))
        with open('tokens.evtx', 'wb') as output:
            output.write(head + fx.checksums(block))
        run = subprocess.run([PROGRAM, '--summary', '--account-json', 'tokens.evtx'],
                             capture_output=True, timeout=10)
        assert run.returncode == 1
        fault, = [row for row in map(json.loads, run.stderr.splitlines()) if row.get('damage')]
        assert (fault['id'], fault['reason']) == (str(last), 'expansion budget'), fault


def one_name():
    """Events with 1000 fields of one name. The search for a free suffix took 13 s for each chunk."""
    block, count = repeat(1, element(inline('a', INSIDE), ref()), b'a' * 1000)
    head = fx.header()
    pack_into('<Q', head, 24, count + 1)
    pack_into('<I', head, 124, fx.crc32(head[:120]))
    with open('names.evtx', 'wb') as output:
        output.write(head + block)
    took = []
    for _ in range(3):
        start = time.monotonic()
        child = subprocess.run([PROGRAM, '--flat', 'names.evtx'], capture_output=True, timeout=60)
        took.append(time.monotonic() - start)
    event = json.loads(child.stdout.splitlines()[1])
    assert child.returncode == 0 and 'a#1000' in event
    # It takes 0.02 s. The best of three, since another job can slow one down.
    assert min(took) < 0.5, took
    print(count, 'events with 1000 fields of one name in', round(min(took), 2), 's')


def long_names():
    """Events with 1000 fields of one long name. A log of 1 MB used to give 2 GB of keys."""
    block, count = repeat(1, element(inline('n' * 250, INSIDE), ref()), b'a' * 1000)
    head = fx.header()
    pack_into('<Q', head, 24, count + 1)
    pack_into('<I', head, 124, fx.crc32(head[:120]))
    with open('long.evtx', 'wb') as output:
        output.write(head + block)
    child = subprocess.run([PROGRAM, '--flat', '--account-json', 'long.evtx'], capture_output=True, timeout=60)
    assert child.returncode == 1 and len(child.stdout) < 2 << 20, (child.returncode, len(child.stdout))
    lines = list(map(json.loads, child.stdout.splitlines()))
    assert lines.pop() == {'__end': 'evtx', 'records': 1, 'status': 1}
    assert [event['__id'] for event in lines] == ['1']
    reasons = [row for row in map(json.loads, child.stderr.splitlines()) if row.get('damage')]
    assert len(reasons) == count - 1
    assert all(row['kind'] == 'unreadable' and row['reason'] in
               ('flat key budget of the record', 'expansion budget of the chunk') for row in reasons)
    print(count, 'events with 1000 long keys give', len(child.stdout), 'bytes')


def key_edge():
    """The four quoted metadata keys use 35 bytes. The value is free."""
    size = len(fx.record(2, b'', 132, b'b'))
    for extra in (0, 1):
        name = 'n' * (16 * size - 35 - 2 + extra)
        block, count = repeat(1, element(inline(name, INSIDE), ref()), b'b')
        head = fx.header()
        pack_into('<Q', head, 24, count + 1)
        pack_into('<I', head, 124, fx.crc32(head[:120]))
        with open('edge.evtx', 'wb') as output:
            output.write(head + block)
        run = subprocess.run([PROGRAM, '--flat', '--account-json', 'edge.evtx'], capture_output=True, timeout=30)
        rows = list(map(json.loads, run.stdout.splitlines()))
        assert run.returncode == extra, run.stderr[:400]
        assert rows.pop() == {'__end': 'evtx', 'records': 1 if extra else count, 'status': extra}
        assert len(rows) == (1 if extra else count) and all(name in row for row in rows)


def separate_keys():
    """Keep both neighbours of a record whose keys do not fit, even in recovery."""
    block, _ = repeat(1, element(inline('n' * 250, INSIDE), ref()), b'a' * 100)
    first = 512 + unpack_from('<I', block, 516)[0]
    last = first + unpack_from('<I', block, first + 4)[0]
    final = fx.record(3, b'', 132, b'b')
    end = last + len(final)
    block[last:] = final + bytes(65536 - end)
    for recover in (False, True):
        live = 1 if recover else 3
        pack_into('<QQQQIII', block, 8, 1, live, 1, live, 128, 512 if recover else last, first if recover else end)
        head = fx.header()
        pack_into('<Q', head, 24, live + 1)
        pack_into('<I', head, 124, fx.crc32(head[:120]))
        with open('separate.evtx', 'wb') as output:
            output.write(head + fx.checksums(block))
        args = [PROGRAM, '--account-json'] + (['--recover'] if recover else [])
        def read(view):
            return subprocess.run([*args, view, 'separate.evtx'], capture_output=True, timeout=10)
        full = read('--jsonl')
        assert full.returncode == 0 and len(full.stdout.splitlines()) == 3, full.stderr
        flat = read('--flat')
        assert flat.returncode == 1, flat.stderr
        before, after, trailer = map(json.loads, flat.stdout.splitlines())
        assert [before['__id'], after['__id']] == ['1', '3']
        assert trailer == {'__end': 'evtx', 'records': 2, 'status': 1}
        fault, = [row for row in map(json.loads, flat.stderr.splitlines()) if row.get('damage')]
        assert fault['id'] == '2' and int(fault['start']) == 4096 + first
        assert fault['kind'] == 'unreadable' and fault['reason'] == 'flat key budget of the record'
        assert (fault.get('source') == 'slack') == recover



def tails():
    """Records behind the event of another: two in a row, one after a false head, and nothing but false heads."""
    def covered(inner, spoil=lambda block, last, end: None):
        block = fx.chunk()
        last, free = unpack_from('<II', block, 44)
        block[free - 4:free - 4 + len(inner)] = inner
        end = free + len(inner)
        pack_into('<I', block, last + 4, end - last)
        pack_into('<I', block, end - 4, end - last)
        pack_into('<I', block, 48, end)
        spoil(block, last, end)
        with open('tail.evtx', 'wb') as output:
            output.write(fx.header() + fx.checksums(block))
        start = time.monotonic()
        child = subprocess.run([PROGRAM, '--flat', '--account-json', 'tail.evtx'], capture_output=True, timeout=30)
        assert child.returncode == 1 and time.monotonic() - start < 3
        spans = [row for row in map(json.loads, child.stderr.splitlines()) if 'start' in row]
        assert all(a['end'] == b['start'] for a, b in zip(spans, spans[1:]))
        return [json.loads(line).get('Event') for line in child.stdout.splitlines()[1:-1]], spans

    word = lambda text: fx.record(9, b'', 1, text.encode('utf-16le'))
    # The last four bytes of the block become the outer size, as when a tool writes it there.
    assert covered(word('one') + word('two') + bytes(4))[0] == ['ok', 'one', 'two']
    false = pack('<IIQ', 0x2a2a, 16 + len(word('one')), 7)
    events, spans = covered(false + word('one') + bytes(4))
    assert events == ['ok', 'one'] and [s['kind'] for s in spans if s.get('at')][-3:] == ['unreadable', 'record', 'unreadable']
    assert covered(pack('<II', 0x2a2a, 28) * 7000)[0] == ['ok']
    # The outer event is broken too: its first token, or its last size.
    broken = lambda block, last, end: block.__setitem__(last + 24, 0xee)
    assert covered(word('one') + bytes(4), broken)[0] == ['one']
    torn = lambda block, last, end: pack_into('<I', block, end - 4, 0)
    assert covered(word('one') + bytes(4), torn)[0] == ['ok', 'one']


def head_in_template():
    """A hidden event with a broken template that has the head of a record in its GUID.
    The event ends at that head, before the place of its fault. This stopped the program."""
    block = fx.chunk()
    last, free = unpack_from('<II', block, 44)
    start = free - 4
    template = start + 38
    body, _ = fx.definition()
    size = int.from_bytes(body[20:24], 'little') + 2
    body = body[:8] + pack('<IIII', 0x2a2a, 28, 0, size) + body[24:] + b'\7\7'
    body = body.replace(pack('<I', fx.NAME), pack('<I', fx.NAME - fx.TEMPLATE + template))
    item = bytearray(fx.record(3, body, 1, b'x\0'))
    pack_into('<I', item, 34, template)
    end = start + len(item) + 4
    block[start:end - 4] = item
    pack_into('<I', block, last + 4, end - last)
    pack_into('<I', block, end - 4, end - last)
    pack_into('<I', block, 48, end)
    with open('head.evtx', 'wb') as output:
        output.write(fx.header() + fx.checksums(block))
    child = subprocess.run([PROGRAM, '--flat', '--account-json', 'head.evtx'], capture_output=True, timeout=30)
    assert child.returncode == 1 and child.stdout.endswith(b'{"__end":"evtx","records":2,"status":1}\n'), child
    fault = [row for row in map(json.loads, child.stderr.splitlines()) if row['kind'] == 'unreadable'][0]
    assert fault['reason'] == 'bytes after end token' and int(fault['at']) > int(fault['end'])


def greedy():
    """Hidden events that unpack to more than a block may cost. The real ones behind them are still read."""
    data, _ = bomb()
    size = int.from_bytes(data[516:520], 'little')
    wide = [fx.record(100 + i, b'', 132, b'a' * 90) for i in range(8)]
    real = [fx.record(2 + i, b'', 132, b'b') for i in range(20)]
    outer = bytearray(data[512:512 + size] + b''.join(wide) + bytes(4))
    for at in (4, len(outer) - 4):
        pack_into('<I', outer, at, len(outer))
    records = bytes(outer) + b''.join(real)
    block = bytearray(data[:512]) + records + bytes(65024 - len(records))
    pack_into('<8sQQQQIII', block, 0, b'ElfChnk', 1, 21, 1, 21, 128, 512 + len(records) - len(real[-1]), 512 + len(records))
    with open('greedy.evtx', 'wb') as output:
        output.write(fx.header() + fx.checksums(block))
    child = subprocess.run([PROGRAM, '--flat', '--account-json', 'greedy.evtx'], capture_output=True, timeout=30)
    ids = [int(json.loads(line)['__id']) for line in child.stdout.splitlines()[:-1]]
    assert child.returncode == 1 and [i for i in ids if i < 100] == list(range(1, 22)), ids
    assert b'expansion budget of the chunk' in child.stderr


def four_gigabytes():
    """A sparse log above 4 GiB. It takes no space, and offsets need 33 bits."""
    limit, _ = resource.getrlimit(resource.RLIMIT_FSIZE)
    count = 65537
    if limit != resource.RLIM_INFINITY and limit < 4096 + count * 65536:
        count = (limit - 4096) // 65536
        print('ulimit -f is too low for 4 GiB: OFFSETS ABOVE 32 BITS ARE NOT TESTED')
    size = 4096 + count * 65536
    fd = os.memfd_create('large')
    os.ftruncate(fd, size)
    os.pwrite(fd, fx.header(min(count, 65535)), 0)
    os.pwrite(fd, fx.chunk(), 4096)
    os.pwrite(fd, fx.chunk(3), size - 65536)
    path = f'/proc/self/fd/{fd}'
    start = time.monotonic()
    child = subprocess.Popen([PROGRAM, '--jsonl', path], stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, pass_fds=(fd,))
    out, err = child.communicate(timeout=120)
    status, used = child.returncode, resource.getrusage(resource.RUSAGE_CHILDREN)
    offsets = [int(json.loads(line)['offset']) for line in out.splitlines()]
    assert status == 1 and len(offsets) == 4 and offsets[2] == size - 65536 + 512, (status, err)
    assert b'should hold events is all zeros' in err and len(err) < 4000
    print(size, 'bytes read in', round(time.monotonic() - start, 1), 's, at most',
          used.ru_maxrss // 1024, 'MiB of memory')
    os.close(fd)


def many_faults():
    """Each chunk is broken. The screen stays short, and memory does too."""
    data = fx.header(300) + (b'ElfChnk\1' + bytes(65528)) * 300
    os.makedirs('broken', exist_ok=True)
    for i in range(50):
        with open(f'broken/{i:02}.evtx', 'wb') as output:
            output.write(data[:4096 + 65536 * 6])
    child = subprocess.run([PROGRAM, 'broken'], capture_output=True, timeout=60, text=True)
    assert child.returncode == 1 and child.stdout.count('\n') < 60, child.stdout
    assert 'more findings in' in child.stdout
    assert '6 places, first at byte 4096: ' in child.stdout, child.stdout


if __name__ == '__main__':
    small_output()
    record_tokens()
    one_name()
    long_names()
    separate_keys()
    key_edge()
    tails()
    head_in_template()
    greedy()
    four_gigabytes()
    many_faults()
