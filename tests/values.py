"""Directed BinXML fixtures. Run like damage.py in a private directory."""

from struct import pack, pack_into

from damage import LAST, change, one
import fixture as fx


def wide(text):
    return text.encode('utf-16le')


def ref(index=0):
    return pack('<BHB', 13, index, 1)


def element(name, text, attr=b''):
    body = name
    if attr:
        body += pack('<I', len(attr)) + attr
    body += b'\x02' + text + b'\x04'
    return pack('<BHI', 65 if attr else 1, 65535, len(body)) + body


def inline(label, offset):
    return pack('<IIHH', offset + 4, 0, fx.hash_name(label), len(label)) + wide(label + '\0')


def log(kind, value, content=None, attribute=False, optional=False):
    # The first name is always inline, so inner elements may refer to it.
    name = inline('Event', fx.NAME - 4)
    attr = b''
    if attribute:
        attr = b'\x06' + inline('Text', fx.NAME + len(name) + 1)
        attr += b'\x0e' + ref()[1:] if optional else ref()
    if content is None:
        child = inline('Value', fx.NAME + len(name) - 4 + 1 + 7)
        content = element(child, ref())
    body = fx.FRAGMENT + element(name, content, attr) + b'\0'
    definition = pack('<II12xI', 0, 1, len(body)) + body
    record = fx.record(1, definition, kind, value)
    block = bytearray(65536)
    end = 512 + len(record)
    pack_into('<8sQQQQIII', block, 0, b'ElfChnk', 1, 1, 1, 1, 128, 512, end)
    block[512:end] = record
    h = fx.header()
    pack_into('<Q', h, 24, 2)
    pack_into('<I', h, 124, fx.crc32(h[:120]))
    return h + fx.checksums(block)


def values():
    stamp = '1970-01-01T00:00:00.0000000Z'
    samples = [
        (1, wide('alpha\0'), 'alpha'), (2, b'\x80\0', '\u20ac'),
        (3, b'\x80', '-128'), (4, b'\xff', '255'),
        (5, pack('<h', -321), '-321'), (6, b'\xff'*2, '65535'),
        (7, pack('<i', -3200000), '-3200000'), (8, b'\xff'*4, '4294967295'),
        (9, pack('<q', -2**63), str(-2**63)), (10, b'\xff'*8, str(2**64-1)),
        (11, pack('<f', -1.5), '-1.5'), (12, pack('<d', 3.25), '3.25'),
        (13, pack('<I', 1), 'true'), (13, pack('<I', 8), '8'),
        (14, b'\x01\xfe', '01FE'),
        (15, bytes(range(16)), '{03020100-0504-0706-0809-0a0b0c0d0e0f}'),
        (16, pack('<Q', 255), '0xff'), (17, pack('<Q', 116444736000000000), stamp),
        (18, pack('<8H', 1970, 1, 4, 1, 0, 0, 0, 0), stamp),
        (18, pack('<8H', 2019, 3, 5, 1, 12, 34, 56, 789), '2019-03-01T12:34:56.7890000Z'),
        (19, bytes.fromhex('010100000000000512000000'), 'S-1-5-18'),
        (20, b'\xff'*4, '0xffffffff'), (21, b'\xff'*8, '0xffffffffffffffff'),
        (32, pack('<Q', 10), '0xa'), (35, wide('<text/>\0'), '<text/>'),
    ]
    for kind, value, expected in samples:
        node = one(log(kind, value), xml=True)[0]
        assert node[0].text == expected, (kind, node[0].text)
        if kind != 14:
            node = one(log(kind | 128, value*2), xml=True)[0]
            assert [child.text for child in node] == [expected]*2, kind
    # The log doesn't say in which code page a machine wrote its ANSI text.
    assert one(log(2, b'caf\xe9'), 'unknown ANSI code page', note=True)[0]['children'][0]['children'] == ['caf\xe9']
    # A NUL token is a value in its own right, even at the end of CDATA.
    for token in [b'\x08\0\0', b'\x07\x01\0\0\0']:
        event = log(0, b'', token)
        assert one(event)[0]['children'] == ['\0']
        assert one(event, 'illegal XML character', xml=True, note=True)[0].text == '[U+0000]'
    mixed = one(log(141, pack('<ii', 1, -2)), xml=True)[0]
    assert [n.text for n in mixed] == ['1', '-2']
    assert one(log(0, b''), xml=True)[0][0].text is None
    assert one(log(33, fx.FRAGMENT+b'\x05\x01\x01\x00x\x00\x00'), xml=True)[0][0].text == 'x'
    assert one(log(1, b'', b'', True, True), xml=True)[0].get('Text') == ''
    assert one(log(0, b'', b'', True, True), xml=True)[0].get('Text') is None
    assert one(log(1, wide(fx.TEXT), b'', True), xml=True)[0].get('Text') == fx.TEXT
    assert one(log(1, wide(fx.TEXT), b'', True))[0]['attributes'] == [['Text', fx.TEXT]]


def limits():
    one(change(fx.NAME+8, b'F'), 'XML name hash')
    one(change(LAST+30, pack('<I', 9)), 'template ID mismatch')
    one(change(fx.TEMPLATE+29, pack('<H', 1)), 'dependency index')
    one(change(LAST+50, b'\x0f'), 'truncated field')
    one(log(1, wide('a'), ref(1)), 'substitution index')
    one(log(142, b'abc'), 'binary array')
    one(log(255, b''), 'unknown substitution type')
    one(log(135, b'\xff'*5), 'truncated field')
    cycle = fx.FRAGMENT + pack('<BBII', 12, 1, 1, fx.TEMPLATE)
    one(log(33, cycle), 'template cycle')
    one(log(1, wide('a'*24000), ref()*80), 'expansion budget')
    # The decoded text fits. Each escaped line crosses the output cap.
    escaped = log(2, b'\r'*24000, ref()*80)
    assert one(escaped, 'output limit') == []
    assert one(escaped, 'output limit', xml=True) == []
    # DEL expands in the terminal filter after the checked tree renderer.
    terminal = log(2, b'\x7f' * 24000, ref() * 80)
    assert one(terminal, 'output limit') == []
    assert one(terminal, 'output limit', xml=True) == []
    # 64 escaped fields of 131071 bytes, 48 literal bytes and
    # 16 bytes of markup including LF fill the line exactly.
    for extra in (48, 49):
        literal = pack('<BBH', 5, 1, extra) + wide('x' * extra)
        edge = log(2, b'\r' * 26214 + b'x', ref() * 64 + literal)
        if extra == 48:
            assert one(edge, xml=True)[0].text.endswith('x' * extra)
        else:
            assert one(edge, 'output limit', xml=True) == []
    # Include the escaped path from damage.one, the envelope and LF.
    for extra in (162, 163):
        literal = pack('<BBH', 5, 1, extra) + wide('x' * extra)
        edge = log(2, b'\r' * 21844, ref() * 64 + literal)
        if extra == 162:
            assert one(edge)[0]['children'][-1] == 'x' * extra
        else:
            assert one(edge, 'output limit') == []
    attr = b'\x06' + pack('<I', fx.NAME) + b'\x48X\0'*999 + b'\x08X\0'
    repeated = element(pack('<I', fx.NAME), ref(), attr)
    small = one(log(132, b'a'*2, repeated), xml=True)[0]
    assert [n.get('Event') for n in small] == ['X'*1000]*2
    assert one(log(132, b'a'*90, repeated), 'expansion budget') == []
    body = ref()
    for _ in range(70):
        body = element(pack('<I', fx.NAME), body)
    one(log(1, wide('a'), body), 'nesting limit')
    one(log(1, wide('a'), element(inline('x:Value', fx.NAME + 28), ref())), 'unbound namespace')
    print('scalar, array, markup and resource checks passed')


if __name__ == '__main__':
    values()
    limits()
