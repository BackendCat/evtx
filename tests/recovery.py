"""Check the damaged records in omerbenamram/evtx v0.18.0 samples."""

import json
from pathlib import Path
import subprocess
import sys

hello = 'Microsoft-Windows-HelloForBusiness%4Operational'
language = 'Microsoft-Windows-LanguagePackSetup%4Operational'
broken = "sample_with_a_bad_chunk_magic"
types = 'types'

# Physical start, ID, fault location and surviving text.
cases = {
    hello: [(8080, 6, 8460, '<EventID>[missing]')],
    language: [(12024, 17, 12404, 'Guid="[missing]"')],
    broken: [
        (12224, 46741, 12692, '<EventID>[missing]'),
        (470632, 47640, 471132, 'Microsoft.W[missing]'),
        (650816, 45933, 651316, 'Microsoft.Windows.ContentDelive[missing]'),
    ],
    'post-Security': [(73608, 104, 74280, '<EventRecordID>104<'), (74288, 105, 74288, '<EventID>4616<')],
    types: [
        (4608, 1, 7276, 'caf\xe9'),
        (8544, 4, 9893, '\xc3\xbcn'),
        (10000, 5, 10433, ''),
        (10544, 6, 10959, ''),
        (14104, 15, 14463, 'x[U+0001][U+0002][U+0008][U+000B][U+000C][U+000E][U+001F]&#x7F;y'),
        (15648, 19, 16023, 'a\ufffdb'),
        (16040, 20, 16413, 'a\ufffdb'),
        (16424, 21, 16787, 'a\ufffd\ufffdb'),
        (17176, 23, 17539, 'x[U+FFFE][U+FFFF]y'),
        (19072, 28, 19595, 'nul[U+0000]inside'),
        (21120, 33, 21653, '\u20ac'),
        (21696, 34, 22055, ''),
        (22072, 35, 22438, 'A\xc3('),
        (22456, 36, 22826, 'A\xe2\u201a'),
        (22840, 37, 23196, 'A[U+0001][U+001F]B'),
        (30552, 56, 30917, '[invalid SYSTEMTIME 0 0 0 0 0 0 0 0]'),
        (30944, 57, 31317, '[invalid SYSTEMTIME 2019 13 0 1 0 0 0 0]'),
        (31344, 58, 31717, '[invalid SYSTEMTIME 2019 2 0 30 0 0 0 0]'),
        (31744, 59, 32117, '[invalid SYSTEMTIME 2019 3 0 1 24 0 0 0]'),
        (32144, 60, 32521, '[invalid SYSTEMTIME 2019 3 0 1 0 0 0 1000]'),
    ],
}
for name in ['security', 'security_bad_string_cache']:
    cases[name] = [(46664, 55, 48533, '>[U+0003]</Data>')]


def check(binary, directory):
    for name, rows in cases.items():
        path, = directory.rglob(name + '.evtx')
        child = subprocess.run([binary, '--xml', '--account-json', path],
                               capture_output=True, timeout=30)
        assert child.returncode == (0 if name in (types, 'security') else 1)
        spans = [s for s in map(json.loads, child.stderr.splitlines()) if s['kind'] == 'partial' or s.get('source') == 'covered']
        lines = [line for line in child.stdout.splitlines() if b'<!-- partial -->' in line[:48] or line.startswith(b'<!-- covered -->')]
        for (start, number, at, text), span, line in zip(rows, spans, lines, strict=True):
            assert (int(span['start']), int(span['id']), int(span['at'])) == (start, number, at)
            assert text.encode() in line, (path, number, line)
            if name in (hello, broken) and number in (6, 46741):
                assert b'1601-' not in line and b'<Computer>DESKTOP-' in line
            if name == language:
                assert b'<EventID>4000<' in line
    print(sum(map(len, cases.values())), 'marked events with surviving data')


if __name__ == '__main__':
    check(sys.argv[1], Path(sys.argv[2]))
