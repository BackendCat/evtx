# Fields, values, account and reasons

The events go to standard output, one on each line that ends with byte 10. The account and all messages go to standard error. Both are UTF-8, and
JSON has one object on each line. Check the status too. A program that writes to a full disk can leave whole lines and still have lost some.

Use `--flat-v1` or `--flat` for the [1.x flat format](stable.md). Read the flags on each event even when the exit status is zero.

## Flat events with `--flat`

One line per event, followed by a count and status. Fields are named so that `jq 'select(.EventID == 4625)'` works. This line comes from record 45 of the
[sample types.evtx](https://github.com/omerbenamram/evtx/tree/v0.18.0/samples/windows).

```json
{"__file":"types.evtx","__offset":"26072","__id":"45","__written":"2026-10-29T23:45:11.7152207Z","Provider_Name":"EvtxTypes-Provider","Provider_Guid":"{b6e3f0a1-7c2d-4e5f-8a9b-0c1d2e3f4a5b}","EventID":7,"Version":"0","Level":"4","Task":"0","Opcode":"0","Keywords":"0x8000000000000000","TimeCreated_SystemTime":"2026-10-29T23:45:11.7152207Z","EventRecordID":"45","Correlation_ActivityID":"{e5476f3d-2ee8-0001-399a-85f6fe67dd01}","Execution_ProcessID":"8728","Execution_ThreadID":"3664","Channel":"EvtxTypes-Provider/Operational","Computer":"runnervmdaln5","Security_UserID":"S-1-5-21-3776380004-1005456608-3524014338-500","Label":"0x01d1d94457579612","FILETIME":"2016-07-08T18:12:51.6816402Z"}
```

| Field | What it is |
|---|---|
| `EventID` | The System event ID as a number from 0 to 65535. If it fails to parse, `--flat` keeps the text. All other values are strings, including process IDs. |
| `Channel`, `Computer`, `Level`, ... | The text of an element in `System`. |
| `TimeCreated_SystemTime`, `Provider_Name`, ... | An attribute there, behind an underscore. Windows normally gives UTC. |
| `TargetUserName`, ... | `Data` in `EventData`, under its `Name`. |
| `Data[0]`, `Data[1]` | `Data` without a name, counted in its order. |
| `Binary` | Bytes as hex digits in capitals, two for each. |
| `UserData.Session.User`, `UserData.Session.@Code` | An element and an attribute elsewhere, by their path. |
| `EventData.Version` | `Data` whose name belongs to a field of `System`, or begins with `__`. |
| `Name#2` | The next free suffix for a repeated name, starting at 2. |
| `__file`, `__offset` | Path as read and byte offset of the record, starting at 0. |
| `__id`, `__written` | The number and the time in the record's header. The time is 1601-01-01 in many exported logs. Prefer `TimeCreated_SystemTime`. |
| `__hidden` | `"true"` on an event found inside another one. Absent on slack. |
| `__source` | `covered`, `slack`, `extra` or `carved`. Absent on ordinary records. |
| `__partial` | `"true"` if the event is [marked](#events-that-are-marked-partial). |

Unnamed fields count only unnamed `Data` elements. Direct text is joined. An empty
leaf with no other attributes gives `""`. An absent value has no field. A dot or
an underscore in a supplied name can look like a path. Use `--jsonl` if structure matters.

A flat key alone cannot establish where a field came from. For example,
an element called `EventID` directly under `Event` can precede `System`.
Its text then takes `EventID`. The System value, which can be numeric,
takes `EventID#2` if that name is free. Use `--jsonl` to check the parent.

For named `Data` fields, the reserved System keys are `EventID`, `Version`, `Level`, `Task`, `Opcode`,
`Keywords`, `EventRecordID`, `Channel` and `Computer`, plus names starting with
`Provider_`, `EventID_`, `TimeCreated_`, `Correlation_`, `Execution_` or `Security_`.

### End of a flat stream

For a completed `--flat` run the last line is a separate object. This
example means 63 event lines and exit status 0.

```json
{"__end":"evtx","records":63,"status":0}
```

There is one such line per invocation, even with multiple files or zero
events. `records` counts the preceding event lines, including partial ones.
`status` is the exit code, also on damage (1) or a failed input (2).
Both are decimal JSON integers. Other views and the account have no end
line. Help and usage errors do not start a stream.

Only the writer can supply an exact `__end` key. Every event starts with
`__file`, `__offset`, `__id` and `__written`. A `Data` name starting with
`__` gets `EventData.` in front. Any other key made from log content that
starts with `__` gets `Event.` in front, including keys assembled from
attributes. Collisions only add suffixes. Quotes and newlines in values
are escaped. Even an entire end object in a value remains text.

The writer flushes events and diagnostics before writing the end line.
A failed output, a closed pipe or an interrupted reader can leave only a
prefix. Require a complete final line with LF, no further bytes and the
right count. Check both the reported status and the process exit. A
missing line means incomplete output, even when the file ends on a valid
event. The line cannot detect deliberate editing of the output.

In Bash use `set -o pipefail` with `evtx --flat FILES | sigma-hits --windows RULES`.
Check `__partial` before interpreting fields. A recovered `EventID` can
be the string `"[missing]"`. Do not infer that there were no matches
from an incomplete stream.

## How values are written

| In the log | Here |
|---|---|
| Time (FILETIME, SYSTEMTIME) | UTC, as `2016-07-08T18:12:51.6816402Z`, with all seven digits that the log has. A log has no time zone. 0 is `1601-01-01T00:00:00.0000000Z`. |
| User or group (SID) | `S-1-5-18`. The name isn't looked up. |
| GUID | `{b6e3f0a1-7c2d-4e5f-8a9b-0c1d2e3f4a5b}`, small letters. |
| Signed and unsigned numbers | Decimal, with `-` below zero. |
| Hex numbers, pointers, `Keywords` | `0x3e7`, small letters, no zeros in front. |
| Floating point | The shortest decimal that gives the same number back, without an exponent. Also `NaN`, `inf`, `-inf`. |
| Boolean | `true`, `false`. Some programs store other numbers, and then the number stands here. |
| Bytes | Hex, capitals, as `01FE`. |
| UTF-16 text | As it is, in any language, with zero characters inside. One zero at the end is dropped. |
| ANSI text | Read as Windows-1252. With a byte over 127 the event is marked `unknown ANSI code page`: on a Russian or Chinese machine these letters come out wrong. Then try `evtx_dump --ansi-codec windows-1251`. |
| Array | The element is repeated once for each item. |
| Embedded XML | Elements, if the log has it as binary XML. Text, if it has it as text. |
| Empty text | `""`. |
| Absent (NULL) | Usually an empty element. An optional attribute or element is left out. |
| Lost to damage | `[missing]`. |

**Where others write something else.** Compared value by value with evtx_dump 0.18.0, python-evtx 0.8.1 and, for 783
events, Windows itself:

- Windows and evtx_dump write `_` for a character that XML can't hold and end a text at a zero character. After the year
  9999 they drop digits. They show `1601-01-01` for an impossible date. evtx_dump shows `0` where bytes are lost.
- Windows writes `true` for any Boolean that isn't 0, and rounds floating point numbers.
- python-evtx writes bytes as base64, hex with zeros in front, an array as one text and times to the microsecond.

## Trees with `--jsonl` and `--xml`

`--jsonl` has `file`, `offset`, `id` and `written` as text, and `tree`. Each element has `name`, `attributes` as pairs, and `children`, which are texts and
elements in their order.

```json
{"file":"sample.evtx","offset":"4608","id":"1","written":"1970-01-01T00:00:00.0000000Z","tree":{"name":"Event","attributes":[],"children":["ok"]}}
```

`--xml` has one document on each line and nothing around them, so parse each line separately.

Both JSON views preserve controls in values. For example, byte 1 in a
text becomes `\u0001` and decodes back to the original character. XML 1.0
cannot represent U+0000 through U+001F except tab, LF and CR, or U+FFFE and
U+FFFF. Only `--xml` substitutes names such as `[U+0001]` and `[U+FFFF]`.
A control alone never drops an event. Size limits still apply after escaping.
DEL, C1 controls and selected direction or line controls use escapes such
as `\u009B` and `&#x9B;`. Decoding can put controls back on your terminal.

## Origin and completeness

Starting in 0.2 a hidden event can be whole. In 0.1 look for the account
reason `event hidden behind another` among partial events. When migrating,
check both flags independently. False flags are absent. In `--json` (an alias
for `--jsonl`), `hidden` and `partial` are booleans, `source` a string.
XML has a leading source comment such as `<!-- covered -->` before any
partial comment. The account uses `source` on decoded records and candidate
failures. Its `kind` describes the decoding result.

| Source | Hidden | Meaning |
|---|---|---|
| `covered` | yes | Found inside the bytes claimed by another record. Later records may reuse its ID. |
| `slack` | no | Old bytes in unused space, read with `--recover`. Usual in healthy logs. Can be a copy of a live event, older than the log or of another log. |
| `extra` | no | The file header did not count this chunk. An open log can do this. |
| `carved` | no | Found by scanning for chunk headers with `--carve`. |

The closest source wins. For example, a covered event inside a raw chunk
says `covered`. Keep the command and byte account for context. Hidden says
where the bytes were, without establishing who put them there. A recovered
record with no detected fault has `kind` of `record`, even when its location
raises damage. See [recovery limits](triage.md#recovery).

## Events that are marked partial

Look for `"partial":true` in a tree, `"__partial":"true"` in flat JSON or
`<!-- partial -->` before XML. Match the file and record offset to the account.
It names one reason. A damaged tail takes precedence over a value repair.

- An XML substitution above is a note. A broken UTF-16 pair becomes U+FFFD,
  and `[invalid SYSTEMTIME ...]` shows all eight words of a bad date. Those
  repairs and an unknown ANSI code page are notes.
- A recovered fragment can have `[missing]` for lost data. A complete event
  can have unexpected bytes behind it. Both count as damage.

A marker can also occur literally. Keep the original file.

## Account

`--account` writes lines for people. Here is a line from `--account-json`.

```json
{"file":"post-Security.evtx","kind":"partial","start":"73608","end":"74288","id":"104","at":"74280","reason":"bytes after end token","damage":true}
```

The lines with `start` and `end` divide each input. Each begins where the one before ended, from 0 to the last byte that was read. Offsets are decimal
text, since JSON numbers can lose digits. `end` is exclusive. A separate `info` or `error` can give `at` without a span.
Each input starts over at 0, even a repeated path. Keep files in separate runs
if their names would coincide. With an account, stderr has no summary.

| `kind` | |
|---|---|
| `file-header`, `chunk-header` | A header. With a `reason`, something in it is odd. |
| `record` | An event. `id` is its number in the record's header. |
| `partial` | An event with a partial mark. |
| `zero` | Only zero bytes. A separate error can report a missing chunk. |
| `unused` | Nonzero slack after the declared end of live data. |
| `unreadable` | Everything else. |
| `info`, `error` | No range, but a fact about the file, `at` a byte. |

`"damage":true` stands on each line that makes the status 1. An `error` without it means that the program could not do its work, and makes the status 2.

## Reasons

A log is a header of 4 KiB and then blocks of 64 KiB, which Windows calls chunks.

**Damage.** Events can be missing, incomplete or changed.

| `reason` | What it means |
|---|---|
| `bytes after end token` | Hidden bytes behind an event, inside its record. `eventlogedit` and tools like it leave this. |
| `event hidden behind another` | An event in those bytes, or inside the record of a broken event. It was read, and is in the output. |
| `raw chunk scan` | Scanning without file-level context. |
| `outside chunk` | Bytes skipped in a raw scan. |
| `bytes after hidden record` | Bytes left between the end of a recovered record and the next boundary. |
| `chunk out of sequence`, `broken circular sequence` | The event numbers jump between two blocks. |
| `record ID out of sequence` | They jump inside a block. |
| `records after the last one are gone` | The file header has counted more events than there are. |
| `records after a closed header` | There are more events than the file header has counted, and it says that the log was closed. |
| `last record offset`, `last record ID`, `last record in empty chunk`, `inconsistent number and ID ranges` | The events of a block are not those that its header names. |
| `record data CRC` | The checksum over live records failed. Decoding still runs. |
| `chunk header CRC`, `chunk header size`, `file CRC`, `header sizes or version`, `inconsistent chunk numbers`, `CRC flags disagree` | A header is wrong, or contradicts another. |
| `record size`, `record size copy`, `record signature`, `short record`, `gap after torn frame` | A framing fault or an uncertain range beside it. |
| `chunk signature`, `free space offset` | A whole block could not be read. |
| `declared chunk is empty` | A block that should hold events is zero. |
| `short chunk`, `missing declared chunks`, `short file header`, `missing file header` | Fewer bytes than expected. |
| `file signature` | This is no `.evtx` file, or its beginning was overwritten. Blocks are read all the same. |
| `name not printable as XML` | XML forbids escapes in names. Try `--jsonl`. |
| `output limit` | The event exceeds 8 MiB. |
| `expansion budget`, `expansion budget of the chunk` | Events that unpack to far more than real ones do were left out. |
| `flat field limit`, `flat field path limit` | Flat output allows 1024 fields including metadata and 1024 bytes per path or key before adding a duplicate suffix. Try `--jsonl`. |
| `flat key budget of the record` | The quoted keys exceed 16 times this record's byte span. Flat output skips the whole event and reports damage, even in slack. Later records have their own allowance. Try `--jsonl`. |

Any other reason on an event is a place where [its encoding](binxml.md) breaks a rule, and the event is left out. These include `attribute list size`,
`bad ANSI byte`, `binary array without item lengths`, `dependency index`, `duplicate expanded attribute`, `duplicate or excess attribute`, `element size`,
`expected a single Event`, `expected attribute`, `expected start tag close`, `expected template instance`, `fragment version`, `invalid array element`,
`invalid namespace binding`, `invalid pointer width`, `invalid XML name`, `missing end token`, `name offset`, `name terminator`, `namespace limit`,
`nesting limit`, `odd UTF-16 byte count`, `outside chunk`, `processing instruction`, `reserved descriptor byte`,
`substitution count`, `substitution index`, `template cycle`, `template ID mismatch`, `template instance version`, `template offset`, `template size`,
`truncated field`, `unbound namespace prefix`, `unexpected BinXML token`, `unknown entity`, `unknown span`, `unknown substitution type`, `unknown value type`,
`unsized literal`, `wrong scalar width`, `XML name hash`.

**Notes.** No event is missing by these alone.

| `reason` | What it means |
|---|---|
| `dirty file header`, `next record ID is behind the records` | The log was copied while it was open, or never closed. Its header is older than its events. |
| `chunk beyond declared count` | Events in blocks that this old header doesn't count. They were read. Some programs skip them. |
| `oldest chunk follows the newest` | A log of a fixed size went round. |
| `nonzero slack` | Old bytes behind the last event of a block. By default the overview counts possible frames. |
| `event in slack` | An old record in unused space was read. The account gives it `source` `slack`. An undecodable frame there is `unreadable` without `damage`. An output limit that drops a decoded event still reports `damage`. |
| `illegal XML character` | XML alone shows a named mark. JSON keeps the character. |
| `unpaired surrogate`, `invalid SYSTEMTIME` | A value was repaired. |
| `unknown ANSI code page` | Text with bytes over 127 that doesn't say its code page. It was read as Windows-1252. |
| `file declares no CRC`, `chunk declares no CRC` | The corresponding checksum test is skipped. |
| `framing resumed from live suffix` | Reading went on behind a broken event. |
| `unknown file flags`, `unknown chunk flags`, `file header padding` | Something in a header that this program doesn't know. |
| `table link outside live data`, `table cycle or duplicate entry`, `invalid name in table`, `overlapping name entries`, `XML name hash in table`, `wrong name bucket`, `short template in table`, `invalid template in table` | The lookup tables of a block are broken. The events were read without them. |

**Failures** include `cannot open file`, `cannot stat file`, `cannot read folder`, `no .evtx file in folder`, `expected a regular file`,
`path is not UTF-8`, `incomplete read`, `unexpected data or read error after file size`, `event output failure, stream incomplete`, `output failure`. Please report an internal failure such as `account does not cover the file`, `chunk worker disconnected`, `chunk worker unavailable`.
