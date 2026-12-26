# First pass over a folder

Work on a copy. Save the table outside the evidence folder.

```sh
evtx --summary Logs > logs.tsv
```

Standard output has a header and one tab-separated row per input file in
reading order, including failures. A folder selects `.evtx` recursively,
ignoring case. Links to files can lead outside the folder. Links to
subfolders are skipped. Ask for `--account-json` to put the byte account on
standard error instead of terminal progress and folder notes.

| Column | How to read it |
|---|---|
| `status` | 0 means no damage detected, 1 damage or raw scan, 2 failure. Check the command status too, especially after an output error. |
| `events`, `hidden`, `partial` | Decoded events in the JSON tree view and two subsets that can overlap. |
| `gaps` | Number of forward jumps greater than one in record header IDs. A jump from 7 to 10 counts once. |
| `resets` | Equal or decreasing header IDs. |
| `xml_gaps` | Forward jumps in consecutive available System EventRecordID fields. A filtered export can have these with continuous header IDs. |
| `back` | Times earlier than the previous available time. A small reversal can reflect buffering or clock adjustment. |
| `1102`, `104` | Clear notices from Microsoft-Windows-Eventlog in Security and System respectively. A matching number alone is insufficient. |
| `untimed` | Events with neither a usable SystemTime nor a usable nonzero record time. |
| `first_utc`, `last_utc` | First and last available times in log order, or `-`. The ordinary overview instead gives the minimum and maximum. |
| `clear_targets` | JSON array of up to eight distinct named channels in encounter order. Security is implied by 1102. A 104 can name another channel in UserData. `null` flags unknown, partial, over 256 bytes or additional targets. |
| `file` | Path, JSON quoted if it contains spaces, control characters or other special bytes. |

After the first four columns, measurements use decoded events in the chain,
including partial events and extra chunks. A hidden event can reuse a live
ID. Counting it would manufacture a reset. After one recognized circular
wrap the oldest run comes first. Read raw scans in physical order. A jump
between raw chunks can just mean two different logs. Missing or unreadable
records can affect the counts. An absent XML ID breaks that comparison.
UTC times use System/TimeCreated/@SystemTime, then the record header. The
comparison accepts a timestamp shaped like `2026-12-26T08:00:00.1234567Z`
with optional fraction and Z. It checks shape, without validating the date.

A clear notice is evidence in the file that holds it. Check the channel,
computer and account in the event. Inspect all notices, including any
recovered ones, with a second pass.

```sh
evtx --recover --flat Logs | jq -c '
  select(.Provider_Name == "Microsoft-Windows-Eventlog" and
        ((.Channel == "Security" and .EventID == 1102) or
         (.Channel == "System" and .EventID == 104))) |
  {__file, __offset, __hidden, __partial, Computer, Channel, EventID,
   target: .["UserData.LogFileCleared.Channel"]}'
```

Check both exit codes. Gaps, clear notices and clock changes can occur
without structural damage. An edited log can have none of these signs.
Compare with forwarded events from the same computer.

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
  without a readable event has an unreadable span and raises status 1.
  Only a surviving tree is emitted. Reused templates can be misleading.
- `--carve` searches at any alignment for `ElfChnk` followed by NUL, header
  size 128 and free offset 512 through 65536. A match takes the next
  65536 bytes or the remaining input on a cut. An earlier false match can
  mask a later one. There is no cross-chunk reconstruction or standalone
  fragment search. Status is at least 1 even if every chunk looks sound.
  Pass disk extracts as explicit files regardless of their extension.

Keep [both marks and the source](json.md#origin-and-completeness). With
[sigma-hits](https://github.com/BackendCat/sigma-hits) 0.1.0, use
`--windows --json` to retain `__hidden` in a matching event. Its partial
count alone cannot tell you whether the hit came from outside the chain.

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
