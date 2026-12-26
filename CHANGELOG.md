# Changelog

## 0.2.0 - 2026-12-26

- Check `hidden` and `partial` separately. A whole covered record now has
  `hidden` alone. Flat fields have the `__` prefix. The byte account uses
  `record` for these events and still reports damage. See [migration notes](docs/json.md#origin-and-completeness).
- `--recover` reads candidates in slack. `--carve` scans for chunks without a
  file header. `source` also identifies chunks beyond the declared count.
  `--json` is an alias for `--jsonl`.
- `--summary` reports record gaps, time reversals, clear notices and their
  targets per file. See [how to interpret each column](docs/triage.md).
- Check recovery bounds and slack partitions in the proved build.
- Reduce memory for the overview, stop early on a closed pipe unless an
  account still needs the input and show progress on slow terminal reads.

## 0.1.0 - 2026-12-26

First release for x86-64 Linux. Run `evtx Logs` on a copy of a Windows
event log folder to see counts, time ranges and damaged files. Use
`--account-json` to locate a gap or a partial event by byte offset.

- `--flat` writes named fields for queries. `--jsonl` keeps the tree.
  Both preserve control characters as escapes. `--xml` marks characters
  that XML cannot represent, for example `[U+0001]`.
- `--flat` ends with a record count and status. Check this line before
  accepting a rule search as complete. A missing line means the stream
  is incomplete.
- An event that a tool like `eventlogedit` hid behind another is read and
  marked. It stands in the account as `event hidden behind another`.
- Old bytes in unused space give a note. Damage gives status 1.
  Argument and I/O failures take precedence with status 2.

A clean result cannot establish that the log is authentic. Read the
[guarantees](docs/guarantees.md) before relying on the account.
