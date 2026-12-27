#!/usr/bin/env python3
"""Plants faults in the code, one at a time. The proofs have to refuse it, or a test has to find it.

usage: faults.py SAMPLES [NAME...]
Run faults.py --check to check every replacement without editing or building.
The full run edits the files of this checkout and puts them back, so it wants a clean one.
EVTX_BUILD is the command that builds a label (bazel build), and EVTX_LABEL goes
before the label. EVTX_FETCH is a command that prints the path of the built program.
"""

import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROOF, FRAME, DOC = '//:framing', 'src/lib.rt', 'document/src/lib.rt'
CLI = '//cli:evtx'

# Name, file, text, text with the fault, label, and the test that finds it or what the refusal says.
FAULTS = [
    ('a byte between two spans is left out', FRAME,
     'spans.push((at, next, label));', 'spans.push((at, next - 1, label));', PROOF, '`chunk`'),
    ('live bytes are called unused', FRAME,
     '    if at >= free {', '    if at + 64 >= free {', PROOF, '`step`'),
    ('the last record of a chunk is refused', FRAME,
     'size > end - at', 'size >= end - at', PROOF, '`frame`'),
    ('a wrong second size is taken', FRAME,
     'if word(bytes, next - 4) as usize != size {', 'if false {', PROOF, '`frame`'),
    ('a wrong checksum over the records goes by', FRAME,
     '            return EVENTS_CRC;', '            return CHUNK_HEADER;', PROOF, '`metadata`'),
    ('one step of the CRC is wrong', FRAME,
     '(x >> 1) ^ 0xedb88320', '(x >> 1) ^ 0xedb88321', PROOF, '`turn`'),
    ('a quote in a text ends the JSON string', 'quoting/src/lib.rt',
     '    if b == 34 {\n        out.extend_from_bytes(b"\\\\\\"");\n    } else if b == 92', '    if b == 92',
     '//quoting', '`json`'),
    ('a template may call itself', DOC,
     'if seen(active, p)', 'if false', '//document', '`resolve`'),
    ('a control is left raw in XML', 'quoting/src/lib.rt',
     '    } else if b < 32 {\n        out.extend_from_bytes(&[91', '    } else if b < 31 {\n        out.extend_from_bytes(&[91',
     '//quoting', '`xml`'),
    ('a control marks a flat event as repaired', 'cli/src/batch.rs',
     '    if xml {', '    if xml || matches!(mode, Format::Flat) {', CLI, 'screen.py'),
    ('the terminal filter grows a line past its limit', 'cli/src/batch.rs',
     'line.len() > render::LIMIT', 'false', CLI, 'values.py'),
    ('an output failure looks like success', 'cli/src/main.rs',
     'let status = if dump.account.failed ||', 'let status = if false ||', CLI, 'io_errors.py:summary output failure'),
    ('a folder scan skips a file named .evtx', 'cli/src/files.rs',
     '.file_name()', '.extension()', CLI, 'screen.py'),
    ('hidden bytes behind an event are not told', 'binxml/src/decode.rs',
     '                        self.fault.get_or_insert(fault);\n', '', CLI, 'screen.py'),
    ('a repaired value hides a fault', 'cli/src/batch.rs',
     'decoded.fault.is_none() && repair.is_some()', 'repair.is_some()', CLI, 'screen.py'),
    ('a gap between two chunks is not told', 'cli/src/check.rs',
     'a.note(file, base + 8, "chunk out of sequence", Damage)?;', '', CLI, 'damage.py'),
    ('unreadable bytes are only a note', 'cli/src/account.rs',
     '_ => ("unreadable", Some(reason(block, start, code)), Level::Damage)',
     '_ => ("unreadable", Some(reason(block, start, code)), Level::Info)', CLI, 'damage.py'),
    ('removed newest events are not told', 'cli/src/check.rs',
     'if self.next_id > newest.saturating_add(1)', 'if self.next_id > newest.saturating_add(100)', CLI, 'screen.py'),
    ('a control character reaches the terminal', 'cli/src/render.rs',
     '[0xc2, c @ 0x80..=0x9f, ..] => Some((2, c as u32)),', '', CLI, 'screen.py'),
    ('small records may grow without a limit', 'binxml/src/decode.rs',
     'self.work -= work - decoder.work;', '', CLI, 'hostile.py'),
    ('the flat view drops a second field of one name', 'cli/src/flat.rs',
     'if self.fields >= FIELDS || key.len() > PATH {',
     'if self.keys.contains_key(key) { return Ok(()); }\n        if self.fields >= FIELDS || key.len() > PATH {',
     CLI, 'projection.py'),
    ('a free suffix is looked for from the start', 'cli/src/flat.rs',
     'let mut n = next;', 'let mut n = 2.min(next);', CLI, 'hostile.py'),
    ('long keys are not charged', 'cli/src/flat.rs',
     'self.left = left;', 'let _ = left;', CLI, 'hostile.py'),
    ('each event may spend the whole chunk budget', 'cli/src/batch.rs',
     'source, span_bytes)', 'source, 65536)', CLI, 'hostile.py'),
    ('the key budget is spent by a few usual events', 'cli/src/flat.rs',
     'KEY_RATIO: usize = 16', 'KEY_RATIO: usize = 1', CLI, 'hostile.py'),
    ('events beyond the key budget go by in silence', 'cli/src/batch.rs',
     'Err(reason) => event.fault = Some((start, reason))',
     'Err(reason) => event.fault = (!reason.starts_with("flat key")).then_some((start, reason))', CLI, 'hostile.py'),
    ('an event is cut where the key budget ends', 'cli/src/flat.rs',
     'return Err(KEY_LIMIT);', 'return Ok(());', CLI, 'hostile.py'),
    ('lost output in slack is treated as a torn frame', 'cli/src/account.rs',
     'error.is_some() && !omitted', 'error.is_some()', CLI, 'projection.py'),
    ('a log can supply the end marker', 'cli/src/flat.rs',
     '        if key.starts_with("__") {', '        if key.starts_with("___") {', CLI, 'projection.py'),
    ('the trailer omits a record', 'cli/src/main.rs',
     'records, status);', 'records.saturating_sub(1), status);', CLI, 'io_errors.py:trailer for 4 records with status 0'),
    ('the trailer hides damage', 'cli/src/main.rs',
     'records, status);', 'records, 0);', CLI, 'io_errors.py:trailer for 0 records with status 1'),
    ('a hidden event that ends with its record is missed', 'cli/src/batch.rs',
     'framing::recovery(b, at, end, strict) != at',
     'framing::recovery(b, at, end, strict) < end && framing::recovery(b, at, end, strict) != at', CLI, 'removed.py'),
    ('hidden events use up the budget of the real ones', 'cli/src/batch.rs',
     'usize::from(inner || label == STALE)', '0', CLI, 'hostile.py'),
    ('a broken event may hide another', 'cli/src/batch.rs',
     'Err(_) => Some(start + 4),', 'Err(_) if label == HIDDEN => Some(start + 4),\n        Err(_) => None,', CLI, 'hostile.py'),
    ('the overview gives the last place as the first', 'cli/src/overview.rs',
     'f.first = f.first.min(at);', 'f.first = at;', CLI, 'hostile.py'),
    ('milliseconds are shifted', 'binxml/src/value.rs',
     '.{:03}0000Z', '.0000{:03}Z', CLI, 'windows.py'),
    ('chunks are written in the order in which they are ready', 'cli/src/main.rs',
     'pending.pop_front().unwrap().recv()', 'pending.pop_back().unwrap().recv()', CLI, 'order.py'),
    ('slack accepts a false trailer', FRAME,
     'if strict && word(bytes, limit - 4) as usize != size {', 'if false {', PROOF, '`recovery`'),
    ('a candidate ending at the limit is refused', FRAME,
     'size < 28 || size > stop - start', 'size < 28 || size >= stop - start', PROOF, '`recovery`'),
    ('slack drops a byte before a candidate', FRAME,
     'parts.push((gap, pos, SLACK));', 'parts.push((gap, pos - 1, SLACK));', PROOF, '`slack`'),
    ('a hidden event loses its flat mark', 'cli/src/flat.rs',
     'flat.field("__hidden", "true", false)?;', '', CLI, 'triage.py'),
    ('repaired hidden events look complete', 'cli/src/batch.rs',
     'let partial = decoded.fault.is_some() || repair.is_some();',
     'let partial = source.is_none() && (decoded.fault.is_some() || repair.is_some());', CLI, 'triage.py'),
    ('a raw signature split across reads is lost', 'cli/src/main.rs',
     'used - 51', 'used', CLI, 'triage.py'),
    ('the summary reverses time comparisons', 'cli/src/summary.rs',
     'if b < a {', 'if b > a {', CLI, 'triage.py'),
    ('a clear on another channel is missed', 'cli/src/batch.rs',
     '(Some("System"), Some(104)) => 104', '(Some("System"), Some(104)) => 0', CLI, 'triage.py'),
    ('old bytes that nobody can read are called damage', 'cli/src/account.rs',
     'let lost = if torn { Level::Info } else', 'let lost = if false { Level::Info } else', CLI, 'triage.py'),
    ('an old record inside an old one is called hidden', 'cli/src/batch.rs',
     'if source == Some("slack") { OLD } else { HIDDEN }', 'HIDDEN', CLI, 'triage.py'),
    ('the last clock step is told as the largest', 'cli/src/summary.rs',
     'step > *most', 'true', CLI, 'triage.py'),
    ('the first number is that of the header, which an export makes new', 'cli/src/summary.rs',
     'point.original.or(point.id)', 'point.id', CLI, 'edits.py'),
    ('events behind a closed header are a note', 'cli/src/check.rs',
     'self.next_id == start {', 'self.next_id >= start {', CLI, 'screen.py'),
    ('every second start of a record in slack is skipped', FRAME,
     '        if end == pos {\n            pos += 1;', '        if end == pos {\n            pos += 2;', PROOF, '`slack`'),
    ('a recovered record needs no signature', FRAME,
     '    if word(bytes, start) != 0x2a2a {\n        return start;', '    if false {\n        return start;', PROOF, '`recovery`'),
]


def build(label):
    command = shlex.split(os.environ.get('EVTX_BUILD', 'bazel build --noshow_progress'))
    run = subprocess.run([*command, os.environ.get('EVTX_LABEL', '') + label], cwd=ROOT,
                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return run.returncode, run.stdout


def run_test(expected, samples):
    fetch = os.environ.get('EVTX_FETCH', 'echo bazel-bin/cli/evtx')
    program = subprocess.run(shlex.split(fetch), cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    program = str((ROOT / program).resolve())
    arguments = [program]
    if expected in ('order.py', 'windows.py'):
        arguments.append(samples)
    elif expected == 'edits.py':
        arguments.append(f'{samples}/security.evtx')
    elif expected == 'removed.py':
        arguments += [f'{samples}/Security_short_selected.evtx', '4', 'hidden.evtx']
    with tempfile.TemporaryDirectory() as work:
        return subprocess.run([sys.executable, ROOT / 'tests' / expected, *arguments], cwd=work,
                              capture_output=True, text=True, timeout=600)


def baseline(samples, tests):
    if not tests:
        return
    code, said = build(CLI)
    if code:
        sys.exit('Original program does not build.\n' + said[-1500:])
    for test in sorted(tests):
        run = run_test(test, samples)
        if run.returncode:
            sys.exit(f'{test} failed before any fault was planted.\n' + run.stderr[-800:])


def main(samples, *names):
    changed = subprocess.run(['git', 'status', '--porcelain'], cwd=ROOT, capture_output=True, text=True)
    changed.check_returncode()
    unknown = set(names) - {entry[0] for entry in FAULTS}
    if unknown:
        sys.exit(f'unknown faults: {sorted(unknown)}')
    if changed.stdout:
        sys.exit('this checkout has changes. The faults go into its files, so take a clean one')
    baseline(samples, {test.partition(':')[0] for name, _, _, _, label, test in FAULTS
                       if label == CLI and (not names or name in names)})
    missed = 0
    for name, file, old, new, label, expected in FAULTS:
        if names and name not in names:
            continue
        path = ROOT / file
        text = path.read_text()
        assert text.count(old) >= 1, (name, 'text not found')
        try:
            path.write_text(text.replace(old, new, 1))
            code, said = build(label)
        finally:
            path.write_text(text)
        if label != CLI:
            found = code != 0 and "error: " in said and "doesn't prove" in said and expected in said
            how = 'refused by the proof of ' + expected.strip('`') if found else 'NOT REFUSED'
        elif code != 0:
            found, how = False, 'does not build, so it shows nothing:\n' + said[-1500:]
        else:
            test, _, check = expected.partition(':')
            run = run_test(test, samples)
            failures = [line for line in run.stderr.splitlines() if line.startswith('AssertionError')]
            found = run.returncode == 1 and any(not check or line == 'AssertionError: ' + check for line in failures)
            how = f'found by {expected}' if found else 'NOT FOUND\n' + run.stderr[-800:]
        missed += not found
        print(f'{name}: {how}', flush=True)
    sys.exit(f'{missed} faults went by' if missed else 0)


if __name__ == '__main__':
    if sys.argv[1:] == ['--check']:
        stale = [name for name, file, old, new, _, _ in FAULTS
                 if old == new or old not in (ROOT / file).read_text()]
        if stale:
            sys.exit('Cannot plant these faults: ' + ', '.join(stale))
        print(f'{len(FAULTS)} fault replacements match the source')
        sys.exit(0)
    main(str(Path(sys.argv[1]).resolve()), *sys.argv[2:])
