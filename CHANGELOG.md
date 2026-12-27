# Changelog

## 1.0.1 - 2026-12-27

The overview and the time range on standard error now use the same
fallback as the summary. For timestamps with an offset or more than
seven fractional digits, they use the record header time if available.
The summary now counts clear events with padded IDs.

XML export skips records with unprintable names and reports status 1.
Use JSON to retain those records.

Folder scans now include files named exactly `.evtx` in any letter case.
Previously, a scan could skip such a file and report no damage.
A skipped link to a folder now gives status 2, including in the last
line of flat output. Name the folder directly to read it. A scan also
returns 2 if it cannot tell whether an entry is a folder, even for a
broken link with no extension.

## 1.0.0 - 2026-12-26

From 0.2.1, keep `--flat` and existing exports. The new spelling
`--flat-v1` selects the same format. The [1.x contract](docs/stable.md)
covers the event fields, end line, exit status and framing interface.
The tests replay exports from all three 0.x releases.

With `--recover`, an output limit could drop a decoded event in slack
without reporting damage. The account now marks the loss and the exit
status is 1 unless a failure takes precedence.

## 0.2.1 - 2026-12-26

- Add optional unproved builds for macOS, ARM64 Linux and older x86-64 Linux PCs. See [installation](docs/portable.md).

- Repeated field paths could turn a 1 MB log into nearly 2 GB of flat
  output. Each event now has its own [key limit](docs/guarantees.md#resource-limits).
  A 64 KiB block can emit at most 1 MiB of keys.
- If an event exceeds that limit, `--flat` skips it and continues.
  The account identifies the record. Both the final line and the exit
  status report damage, including with `--recover`. Try `--jsonl` for the tree.

## 0.2.0 - 2026-12-26

- **Changed:** an event found inside another one is `hidden`. It is `partial` only
  if it is damaged or repaired. A filter that looked for `partial` alone misses
  it now. Use sigma-hits 0.2 or later with this version. Flat fields have the `__` prefix. The byte account uses
  `record` for these events and still reports damage. See [migration notes](docs/json.md#origin-and-completeness).
- `--recover` reads old records in unused space and gives them `source` `slack`.
  They are usual, so they are neither hidden nor damage. `--carve` scans for chunks without a
  file header. `source` also identifies chunks beyond the declared count.
  `--json` is an alias for `--jsonl`.
- `--summary` writes one row per file: record gaps, clock steps, clear notices
  and the first and last number and time. See
  [what healthy and edited logs show](docs/triage.md).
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
