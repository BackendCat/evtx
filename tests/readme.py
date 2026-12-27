#!/usr/bin/env python3
"""Runs the calls that README.md shows, and compares what it shows with what comes. usage: readme.py EVTX EXAMPLES

EXAMPLES is the folder examples/ of fox-it/danderspritz-evtx. It leaves out the downloads.
Without arguments it only checks that each option in the texts is one of the program, and that the texts are ASCII.
"""

import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
readme = (root / 'README.md').read_text()
texts = {name: (root / name).read_text() for name in
         ['README.md', 'CHANGELOG.md', 'CONTRIBUTING.md', 'SECURITY.md', 'docs/guarantees.md', 'docs/json.md', 'docs/design.md', 'docs/triage.md', 'docs/stable.md', 'docs/library.md', 'docs/portable.md', 'docs/binxml.md', 'THIRD_PARTY.md']}

usage = re.search(r'const USAGE: &str = "(.*?)";', (root / 'cli/src/main.rs').read_text(), re.DOTALL)[1]
options = set(re.findall(r'(?<![\w-])--[a-z][a-z0-9-]*', usage))
assert len(readme.split()) <= 900
for name, text in texts.items():
    for link in re.findall(r'\]\(([^ )]+)\)', text):
        if '://' not in link and not link.startswith('#'):
            assert (root / name).parent.joinpath(link.split('#')[0]).is_file(), (name, link)
    assert text.isascii(), (name, [c for c in text if not c.isascii()][:5])
    for call in re.findall(r'^\s*(?:\$ |`)?((?:\./)?evtx .*)$', text, re.MULTILINE):
        call = re.split(r'`|\| ', call)[0]
        for option in shlex.split(call):
            if option == '--':
                break
            if option.startswith('--'):
                assert option in options, (name, option)
version = re.search(r'version = "(.*)"', (root / 'MODULE.bazel').read_text())[1]
assert f'VERSION: &str = "{version}"' in (root / 'cli/src/main.rs').read_text()
assert f'## {version} ' in texts['CHANGELOG.md'] and f'v{version}/evtx-{version}-linux' in readme

# Each reason that the code can give stands in docs/json.md, and no other.
sources = [path for folder in ('cli/src', 'binxml/src') for path in (root / folder).glob('*.rs')
           if path.name not in ('explain.rs', 'overview.rs')]
code = {text for path in sources for text in
        re.findall(r'"([A-Za-z.][\w.\-]*(?: [\w.\-,]+)+)"', path.read_text().split('#[test]')[0])
        if not text.startswith('only one of')}
# Emergency message if even the regular account fails.
if r'\"reason\":\"output failure\"' in (root / 'cli/src/main.rs').read_text():
    code.add('output failure')
listed = set(re.findall(r'`([A-Za-z.][\w.\-]*(?: [\w.\-,]+)+)`', texts['docs/json.md'][texts['docs/json.md'].index('## Reasons'):]))
assert code == listed, (code - listed, listed - code)

# The final read can return either data or an error, in both reader modes.
explanations = (root / 'cli/src/explain.rs').read_text()
message = re.search(r'"unexpected data or read error after file size" =>\s*"([^"]*)"', explanations)[1]
assert 'grew' in message and 'read failed' in message, message

assert re.findall(r'tag = "v([\d.]+)"', texts['docs/library.md']) == [version]
if len(sys.argv) > 1:
    program, examples = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    assert program.name == 'evtx' and os.access(program, os.X_OK)
    blocks = re.findall(r'<!-- (script|output) -->\n```\w+\n(.*?)```\n(?:<!-- status (\d+) -->)?', readme, re.DOTALL)
    assert [kind for kind, _, _ in blocks] == ['script', 'output'] * 2
    with tempfile.TemporaryDirectory() as work:
        for name in ('pre', 'post'):
            shutil.copy(examples / f'{name}-Security.evtx', work)
        for (_, script, _), (_, output, status) in zip(blocks[::2], blocks[1::2]):
            # The downloads are here already.
            script = re.sub(r'^(?:curl|tar|PATH=).*\n', '', script, flags=re.MULTILINE)
            run = subprocess.run(['bash', '-c', script], cwd=work, capture_output=True, text=True,
                                 env={**os.environ, 'PATH': f'{program.parent}:{os.environ["PATH"]}'})
            assert (run.returncode, run.stdout) == (int(status or 0), output), (script, run)
    # The event that was hidden in one log is in the other, which was copied before.
    events = []
    for name in ('pre', 'post'):
        run = subprocess.run([program, '--jsonl', examples / f'{name}-Security.evtx'], capture_output=True, text=True)
        events += [e for e in map(json.loads, run.stdout.splitlines()) if e['id'] == '105' and
                   (name == 'pre' or e['offset'] == '74288')]
    assert len(events) == 2 and events[0]['tree'] == events[1]['tree'] and events[1]['hidden'] and 'partial' not in events[1]
    print(len(blocks) // 2, 'examples of README.md give what it shows')
