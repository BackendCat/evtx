#!/usr/bin/env python3
"""Runs the calls that README.md shows, and compares what it shows with what comes. usage: readme.py EVTX EXAMPLES

EXAMPLES is the folder examples/ of fox-it/danderspritz-evtx. A line with only ... stands for any lines.
Without arguments it only checks that each option in the texts is one of the program, and that the texts are ASCII.
"""

import json
import os
from pathlib import Path
import re
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
readme = (root / 'README.md').read_text()
texts = {name: (root / name).read_text() for name in
         ['README.md', 'CHANGELOG.md', 'CONTRIBUTING.md', 'SECURITY.md', 'docs/guarantees.md', 'docs/json.md', 'docs/design.md', 'docs/binxml.md', 'THIRD_PARTY.md']}

usage = re.search(r'const USAGE: &str = "(.*?)";', (root / 'cli/src/main.rs').read_text(), re.DOTALL)[1]
assert len(readme.split()) <= 900
for name, text in texts.items():
    for link in re.findall(r'\]\(([^ )]+)\)', text):
        if '://' not in link and not link.startswith('#'):
            assert (root / name).parent.joinpath(link.split('#')[0]).is_file(), (name, link)
    assert text.isascii(), (name, [c for c in text if not c.isascii()][:5])
    for call in re.findall(r'^\s*(?:\$ |`)?(evtx .*)$', text, re.MULTILINE):
        call = re.split(r'`|\| ', call)[0]
        for option in re.findall(r'(?<![\w-])--[a-z][a-z-]*', call):
            assert option in usage, (name, option)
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

if len(sys.argv) > 1:
    program, examples = Path(sys.argv[1]).resolve(), sys.argv[2]
    assert program.name == 'evtx' and os.access(program, os.X_OK)
    shown = 0
    for block in re.findall(r'```text\n(.*?)```', readme, re.DOTALL):
        for call, output in re.findall(r'^\$ (.*)\n((?:(?!\$ ).*\n)*)', block, re.MULTILINE):
            path = f'{program.parent}:{os.environ["PATH"]}'
            run = subprocess.run(['bash', '-o', 'pipefail', '-c', call], cwd=examples, capture_output=True, text=True,
                                 env={**os.environ, 'PATH': path})
            assert run.returncode == (1 if 'post-Security.evtx' in call else 0), (call, run.stderr)
            pattern = re.escape(output).replace(re.escape('...\n'), r'(?:.*\n)*')
            assert re.fullmatch(pattern, run.stdout), (call, run.stdout, run.stderr)
            shown += 1
    assert shown >= 3
    # The event that was hidden in one log is in the other, which was copied before.
    events = []
    for name in ('pre', 'post'):
        run = subprocess.run([program, '--jsonl', f'{examples}/{name}-Security.evtx'], capture_output=True, text=True)
        events += [e for e in map(json.loads, run.stdout.splitlines()) if e['id'] == '105' and
                   (name == 'pre' or e['offset'] == '74288')]
    assert len(events) == 2 and events[0]['tree'] == events[1]['tree'] and events[1]['partial']
    print(shown, 'calls of README.md give what it shows')
