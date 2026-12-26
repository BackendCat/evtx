"""Small synthetic EVTX files with inline names and a shared template."""

from struct import pack, pack_into
from zlib import crc32


FRAGMENT = b'\x0f\x01\x01\x00'
TEXT = 'line\n"\\<&>\t\r</Event>\n<Event>\U0001f308'
TEMPLATE = 512 + 24 + len(FRAGMENT) + 10
NAME = TEMPLATE + 24 + len(FRAGMENT) + 11


def header(chunks=1):
    block = bytearray(4096)
    pack_into('<8sQQQIHHHH', block, 0, b'ElfFile', 0, chunks - 1, chunks * 2 + 1,
              128, 1, 3, 4096, chunks)
    pack_into('<I', block, 124, crc32(block[:120]))
    return block


def hash_name(label):
    name_hash = 0
    for c in label:
        name_hash = (name_hash * 65599 + ord(c)) % 65536
    return name_hash


def definition():
    label = 'Event'
    name_hash = hash_name(label)
    link = pack('<IHH', 0, name_hash, len(label)) + (label + '\0').encode('utf-16le')
    content = pack('<I', NAME) + link + b'\x02\x0d\x00\x00\x01\x04'
    body = FRAGMENT + pack('<BHI', 1, 65535, len(content)) + content + b'\0'
    return pack('<II12xI', 0, 1, len(body)) + body, name_hash


def record(number, inline, kind, value):
    body = FRAGMENT + pack('<BBII', 12, 1, 1, TEMPLATE) + inline
    body += pack('<IHBx', 1, len(value), kind) + value + b'\0'
    body += bytes(-(28 + len(body)) % 8)
    size = 28 + len(body)
    return pack('<IIQQ', 0x2a2a, size, number, 116444736000000000) + body + pack('<I', size)


def checksums(block):
    end = int.from_bytes(block[48:52], 'little')
    pack_into('<I', block, 52, crc32(block[512:end]))
    pack_into('<I', block, 124, crc32(block[:120] + block[128:512]))
    return block


def chunk(first=1, kind=1, value=None):
    template, name_hash = definition()
    one = record(first, template, 1, TEXT.encode('utf-16le'))
    two = record(first + 1, b'', kind, value if value is not None else b'o\0k\0')
    block = bytearray(65536)
    end = 512 + len(one) + len(two)
    pack_into('<8sQQQQIII', block, 0, b'ElfChnk', first, first + 1, first, first + 1,
              128, 512 + len(one), end)
    pack_into('<I', block, 128 + name_hash % 64 * 4, NAME)
    pack_into('<I', block, 384 + 4, TEMPLATE)
    block[512:end] = one + two
    return checksums(block)


if __name__ == '__main__':
    import sys
    sys.stdout.buffer.write(header() + chunk())
