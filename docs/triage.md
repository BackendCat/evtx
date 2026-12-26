# First pass over a folder

Work on a copy. Save the table outside the evidence folder.

```sh
evtx --summary Logs > logs.tsv
column -t -s "$(printf '\t')" logs.tsv | less -S
```

Standard output has a header and one tab-separated row per input file in
reading order, including failures. Standard error says in words what is
damaged and why a file was not read. A folder selects `.evtx` recursively,
ignoring case. Links to files can lead outside the folder. Links to
subfolders are skipped. With `--account-json` standard error has the byte
account instead. Take columns by name, since later versions can add some.

**No column is a verdict.** Healthy logs have some of these signs, and an
edited log can have none. Read [healthy logs](#what-healthy-logs-show) and
[edited logs](#what-an-edit-leaves) before you write a row into a report.

| Column | How to read it |
|---|---|
| `status` | 0 means no damage detected, 1 damage or raw scan, 2 failure. In a row with 2 the zeros mean nothing. Check the command status too, especially after an output error. |
| `events`, `partial` | Decoded events, and how many of them are damaged or repaired. With `--recover` both count slack too. |
| `hidden` | Events found inside the bytes of another one. |
| `slack` | Old records in unused space. Without `--recover` they are counted by their frame alone, and many can't be read any more. |
| `gaps` | Number of forward jumps greater than one in the record headers. A jump from 7 to 10 counts once. |
| `xml_gaps` | The same in the EventRecordID inside the events. |
| `resets` | Equal or decreasing numbers in the record headers. |
| `back` | Times earlier than the previous available time. |
| `back_max`, `back_at` | The largest of these steps in seconds, and the UTC time from which the clock went back. |
| `1102`, `104` | Clear notices from Microsoft-Windows-Eventlog in Security and System respectively. A matching number alone is insufficient. |
| `untimed` | Events with neither a usable SystemTime nor a usable nonzero record time. |
| `first_id`, `last_id` | EventRecordID of the oldest and the newest event in log order, else the number in the record header. |
| `first_utc`, `last_utc` | First and last available times in log order, or `-`. After a clock step the last can be before the first. The ordinary overview instead gives the minimum and maximum. |
| `clear_targets` | JSON array of up to eight distinct named channels in encounter order. Security is implied by 1102. A 104 can name another channel in UserData. `null` flags unknown, partial, over 256 bytes or additional targets. |
| `file` | Path, JSON quoted if it contains spaces, control characters or other special bytes. |

From `gaps` on, measurements use decoded events in the chain, including
partial events and extra chunks. A hidden event can reuse a live
number, and counting it would make up a reset. After one recognized circular
wrap the oldest run comes first. Read raw scans in physical order. A jump
between raw chunks can just mean two different logs. Missing or unreadable
records can affect the counts. An absent XML ID breaks that comparison.
UTC times use System/TimeCreated/@SystemTime, then the record header. The
comparison accepts a timestamp shaped like `2026-12-26T08:00:00.1234567Z`
with optional fraction and Z. It checks shape, without validating the date.

## What healthy logs show

We ran this over the six Windows sets of [evtx-baseline v0.8.5](https://github.com/NextronSystems/evtx-baseline/releases/tag/v0.8.5)
that hold one computer each: Windows 7, 10 and 11, Server 2022, one as a domain controller and one on Azure. Its authors
publish them as logs of normal use. Of 1884 files 546 have events.

- None has `status` 1, `hidden`, `gaps`, `xml_gaps` or `resets`. One of these in a file straight from a computer needs an explanation.
- **200 of the 546 have `back`**, up to 53 times in one log. In 194 the largest step is over a minute, mostly hours.
- 20 begin above number 1. One Security log has a 1102, and three System logs have a 104.

| You see | Usual cause |
|---|---|
| `back_max` of hours, at about the same `back_at` in many logs | The computer's clock was set. Setup does this once on a new Windows. System has it as event 1 of Kernel-General, Security as 4616. One log that has such a step alone needs a look. |
| `back` with a `back_max` under a minute | A service reported late, or the clock was synchronized, also after sleep. |
| `first_id` above 1 | The log was full, and new events replaced the oldest. Or it was cleared: in these Windows 11 and Azure sets the numbers went on after that, and System or Security names it with a 104 or 1102. Removed first events look the same. |
| `xml_gaps` without `gaps` | An export with a filter: it gives new header numbers, and the events keep theirs. 251 of 610 public samples, most of them of attacks, are so. In a file that is said to come straight from `winevt\Logs`, ask how it was made. |
| `slack` | Windows reuses blocks without wiping them. |
| "copied while the log was open" | A copy of a running Windows. |
| `104` | Somebody cleared a log, and `clear_targets` names which. |

## What an edit leaves

`tests/edits.py` edits one public log of 2261 events and
repairs all checksums. A tool that does this well leaves no damage.

| Edit | Record numbers after it | `status` | What the row shows |
|---|---|---|---|
| One event covered by the one before it, as `eventlogedit` does | as they were | 1 | `hidden` 1, `gaps` 1, `xml_gaps` 1 |
| | new in the headers | 1 | `hidden` 1, `xml_gaps` 1 |
| The same, and its bytes wiped | new everywhere | 1 | Only the status. The account names the place. |
| Three events at the end of a block, or a whole block, removed | as they were | 1 | `gaps` 1, `xml_gaps` 1 |
| | new in the headers | **0** | `xml_gaps` 1 |
| | new everywhere | **0** | **Nothing** |
| The first block removed | as they were, or new in the headers | **0** | `first_id` is 92 |
| | new everywhere | **0** | **Nothing** |
| The last three events or the last block removed | as they were | **0** | **Nothing**, but for a lower `last_id`. If the bytes were not wiped, [`--recover`](#recovery) finds the events. |

So a clean row can't clear a log. Compare `first_id`, `last_id` and `events`
with an earlier copy, a backup or forwarded events of the same computer.

## Clear notices

A clear notice is evidence in the file that holds it. Check the channel,
computer and account in the event. Inspect all notices, including any
recovered ones, with a second pass.

```sh
evtx --recover --flat Logs | jq -c '
  select(.Provider_Name == "Microsoft-Windows-Eventlog" and
        ((.Channel == "Security" and .EventID == 1102) or
         (.Channel == "System" and .EventID == 104))) |
  {__file, __offset, __source, __partial, Computer, Channel, EventID,
   target: .["UserData.LogFileCleared.Channel"]}'
```

Check both exit codes. To see between which numbers a log jumps:

```sh
evtx --flat LOG | jq -rn '
  foreach (inputs | select(.__file and .__hidden == null) | .EventRecordID | tonumber?) as $n
    ({}; {old: .new, new: $n}; select(.old and .new > .old + 1) | "\(.old) \(.new)")'
```

## Recovery

```sh
evtx --recover --flat --account-json Logs > events.jsonl 2> bytes.jsonl
evtx --carve --recover --json cut.bin > cut.jsonl
```

- A record can cover another one. The reader looks behind the end token
  or inside a failed record. An enclosing record can overwrite the final
  size copy. A conflicting size without a matching enclosing frame makes
  the inner record partial if it can be read.
- The reader checks chunks beyond the declared count by default. These
  can be ordinary writes since the last file header update.
- `--recover` also looks through nonzero slack for a signature and matching
  sizes inside one chunk. The first matching frame takes precedence. A
  fragment without a matching frame can remain unused bytes. A frame
  without a readable event has an unreadable span. That is usual in old
  bytes and raises no status. Only a surviving tree is emitted. If its
  [flat keys](guarantees.md#resource-limits) do not fit, the omission
  raises status 1. Reused templates can be misleading.
- An event from slack is no removed event by itself. It can be a copy of a
  live one, older than the first live one, or of another log. First look
  for its number and time among the live events of the same channel.
- **An old event of the log's own channel with a number above `last_id` is
  different.** It stays if somebody cuts off the last events and doesn't wipe
  them. The six healthy sets have 3501 old events of
  the log's own channel, and none of them is so.
- `--carve` searches at any alignment for `ElfChnk` followed by NUL, header
  size 128 and free offset 512 through 65536. A match takes the next
  65536 bytes or the remaining input on a cut. An earlier false match can
  mask a later one. There is no cross-chunk reconstruction or standalone
  fragment search. Status is at least 1 even if every chunk looks sound.
  Pass disk extracts as explicit files regardless of their extension.

Keep [both marks and the source](json.md#origin-and-completeness).
[sigma-hits](https://github.com/BackendCat/sigma-hits) from 0.2 marks a hit
on a hidden event. 0.1.0 knows only `__partial`, and a keyword rule there can
hit a word in `__source`. A hit on an event from slack has no mark in its
text report. Use `--windows --json` and look for `__source`.

## Other readers

These are emitted counts on selected public examples from
[Fox-IT](https://github.com/fox-it/danderspritz-evtx/tree/5e0adbee6d06bf640133815e8a21b37a371281d2/examples)
and the [evtx samples](https://github.com/omerbenamram/evtx/tree/v0.18.0/samples).
The last row takes bytes [4096,135168) of post-Security. Counts include
partial output here. They do not establish ground truth.

| File | evtx 0.2 | evtx_dump | python-evtx | EVTXtract complete | Velociraptor |
|---|---:|---:|---:|---:|---:|
| pre-Security | 123 | 123 | 123 | 123 | 123 |
| post-Security | 127 | 126 | 126 | 126 | 126 |
| sysmon | 358 | 358 | 41 | 358 | 358 |
| WorkFolders WHC | 2 | 2 | 0 | 0 | 0 |
| TerminalServices RemoteConnectionManager, 2-vss_0 | 2040 | 2040 | 1774 | 2041 | 1775 |
| post-Security chunks | 127 | 126 | 0 | 126 | 126 |

Used `--recover` here and `--recover-records` in
[evtx_dump](https://github.com/omerbenamram/evtx) 0.18.0, adding
`--carve` on the cut. Counted successful XML renders from
[python-evtx](https://github.com/williballenthin/python-evtx) 0.8.1,
complete records reported by [EVTXtract](https://github.com/williballenthin/EVTXtract)
0.2.3, and rows from Velociraptor 0.77.6 `parse_evtx` or
[carve_evtx](https://docs.velociraptor.app/vql_reference/parsers/carve_evtx/)
on the cut. EVTXtract also reports incomplete finds. It reported two
in WorkFolders. Both events decoded here name the Kernel-WHEA channel.
A file name alone can misattribute recovered events.

In TerminalServices, EVTXtract returns one extra EventRecordID, 463403.
Here a slack frame at byte 304144 has that header ID. Its template ID
disagrees with the referenced definition. The account marks that range
unreadable. The counts alone cannot settle which fields survive.

For timelines and per-log metrics see
[Hayabusa](https://github.com/Yamato-Security/hayabusa).
[Juntei](https://github.com/Yamato-Security/juntei/blob/main/docs/carve-evtx.md)
also offers slack recovery and reconstruction. This reader keeps a byte
account alongside the stream and leaves the original file alone.
