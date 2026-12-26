# Changelog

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
