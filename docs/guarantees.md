# What evtx promises

Use a proved build and a stable copy of a regular file. Each proof is about
the function or definition named in its row. Most say what happens *if*
a result is returned. A reader that rejects everything could pass many
such checks. Acceptance of real logs is tested separately.

## Find gaps

| Promise | Held by | Where |
|---|---|---|
| The framer divides the supplied header or chunk into adjacent, nonempty ranges from zero to the input length. | proof | `src/lib.rt`, `header` and `chunk`, `Covers` |
| An accepted record frame has the signature, at least 28 bytes and two matching lengths. | proof | `chunk`, `Checked` and `Sound` in `specs/Lib.antt` |
| At an existing span start at or after byte 512 of a 65536-byte chunk, a frame meeting those conditions and ending by the declared free offset is kept if that offset is at most 65536. | proof | `specs/Lib.antt`, `kept` |
| In the original chunk partition a zero range contains only zeros. An unused range starts at or after the declared free offset and includes a nonzero byte. | proof | `Sound`, tags 4 and 18 |
| Each framing fault code implies the corresponding failed check, including a CRC mismatch when a bad CRC is reported. | proof | `FileFault`, `Fault`, `MetadataFault`, `feed` |
| For a valid start at or before the slice end, `slack` partitions that suffix without gaps or overlaps. Each part is a remainder or a frame with both lengths matching. No frame ending within the slice starts in a remainder. | proof | `src/lib.rt`, `slack`, `Covers`, `Gap` and `Recovered` |
| `recovery` returns the start or a larger end within the supplied limit and slice, with signature and matching first size. Strict mode requires both sizes. A matching candidate of at least 28 bytes at the given start within valid bounds must be returned. | proof | `recovery`, `accepted` and `kept` |
| A positive prefix with any mark and a partition of the rest preserve coverage when appended to the preceding partition at its end. | proof | `specs/Lib.antt`, `subdivide` |
| On a completed read the account spans cover the file in order, even after a cut. | runtime check and tests | `cli/src/account.rs`, `tests/triage.py`, `tests/damage.py` `check` and `exhaustive`, `tests/formats.py` `audit` |
| A good sample yields its events. Unexpected bytes after the end token inside a record raise damage, even with valid CRCs. | tests | `tests/streams.py` `read`, `tests/removed.py`, `tests/screen.py` `old_header` |
| An event that another record covers is read and marked, if its first size and its content are whole. | tests | `tests/removed.py`, `tests/hostile.py` `tails`, `tests/readme.py` against the log before the edit |
| Hidden events that unpack to a lot do not push out the real ones behind them. | tests | `tests/hostile.py` `greedy` |

These are local contracts. `Gap` excludes returning all slack as unused
when a frame fits. Frames can overlap. A start inside another accepted
frame can still go unseen. The reverse implication for `recovery` rules
out always refusing a matching candidate at the supplied offset. The CLI
chooses the slice, splits covering records, finds raw chunks and matches
fields to marks. Tests check these joins. No proof establishes that every
event is found. The free offset comes from the log.
Flag 4 can disable a CRC check. Framing does not establish the truth of a
timestamp, ID or header. The CLI decides severity and supplies English reasons.

## Read an event

| Promise | Held by | Where |
|---|---|---|
| An accepted template definition ends within the supplied window and its offset is absent from the supplied active list. | proof | `document/src/lib.rt`, `resolve` |
| Instance fields partition the payload. Given that partition, a successful reference selects a field within it. | proof | `instance`, `reference`, `Payload` |
| Each value of 783 events is what Windows shows, but for [named differences](json.md#how-values-are-written). | tests | `tests/windows.py` |
| Charging work spends both counters as specified or declines without spending either. | proof | `charge` |
| The reader refuses a template that refers to itself and reports exhaustion of a shared chunk budget. | tests | `tests/values.py` `limits`, `tests/hostile.py` `small_output` |
| For a supplied tree the XML and JSON tree renderers preserve order and produce the specified line within 8 MiB including LF, or clear the buffer if too large. | proof | `document/src/lib.rt`, `line`, `json_line` |
| In escaped strings a quote cannot end a JSON value early and no raw byte below 32 remains in XML. | proof | `quoting/specs/Lib.antt`, `protected_json` and `protected_xml` |
| XML shows a name for a forbidden control. Both JSON views preserve the character. The final line still has to fit after terminal escaping. | proof, and tests for decoding, metadata, flat output and the final filter | `line`, `json_line`, `tests/screen.py` `terminal`, `tests/values.py` `limits` |

The renderer assumes suitable names and a caller-supplied JSON prefix.
The [expansion model](binxml.md#bounds-and-proof-boundary) starts with
resolved tokens. Its bound does not prove that the byte reader puts every
charge in the right place. Only the CLI joins these parts and handles files.

## Together

| Promise | Held by | Where |
|---|---|---|
| For each record emitted on the sample logs, the other views emit a corresponding line or report damage at that offset. | tests | `tests/formats.py` `compare` and `audit` |
| A duplicate flat key gets a suffix. Keys from the log cannot supply `__end`, `__partial`, `__source` or `__hidden`. | tests | `tests/projection.py` `project`, including a forged final line and an attribute |
| A completed flat dump ends with one `{"__end":"evtx","records":N,"status":S}` line. N counts events, S is the exit status. Neither can be supplied by the log. | tests | `tests/io_errors.py` `completed`, `tests/formats.py` `check` |
| The CLI flushes both streams before sending the final line. It withholds the line on a failed event or account write. | tests | `tests/io_errors.py`, full sinks, closed pipe and interrupted writer |
| Worker count and retrying a large batch leave order and bytes unchanged. | tests | `tests/order.py` `compare` |
| A second read sees the current copy. Reading leaves input bytes and names alone. Repeated arguments repeat output. | tests | `tests/lifetime.py` `history` |
| Damage gives status 1. Argument and I/O errors take precedence with 2. A full event sink can leave a complete account and incomplete output. | tests | `tests/io_errors.py` `invoke`, `tests/screen.py` `folders` |
| The overview reports an event count and time range when times are available, and flags damage near the affected file. | tests | `tests/readme.py`, `tests/screen.py` `folders` |
| Hidden and partial are independent. A repaired hidden event has both. An event from slack is never called hidden, and slack that can't be read is no damage. | tests | `tests/triage.py`, `tests/streams.py` |
| A summary includes failed paths, counts forward jumps, clock reversals and provider-specific clear notices, and gives the largest reversal and the first and last number. | tests | `tests/triage.py` |
| Of fourteen edits of a healthy log with repaired checksums, the summary shows [those that the table names](triage.md#what-an-edit-leaves). Some leave nothing. | tests | `tests/edits.py` |
| Offsets beyond 4 GiB survive in JSON. | tests | `tests/hostile.py` `four_gigabytes` with a sufficient file size limit |

Flat event metadata comes from the CLI. It prefixes log keys starting with
`__` and escapes newlines in values. Require the [final line](json.md#end-of-a-flat-stream)
and check its count, status and the process exit. The trailer only describes
what was emitted. An unreadable event can give status 1 and a correct count.

## Resource limits

These are implementation limits. The proofs of local operations do not
bound the time or memory of the program.

- Each 64 KiB chunk has 524288 decoding steps and 8 MiB of charged input
  for framed events. Covered and slack events share a separate 131072
  steps and 2 MiB. Each record also has at most 65536 steps and 2 MiB.
  Reusing a template costs work each time. These counters can run out
  before the end of a chunk. See [the charging rules](binxml.md#bounds-and-proof-boundary).
- Content depth must be below 64. A template already active cannot be
  entered again. Header table walks mark visited offsets. Namespaces
  allow 256 active bindings and 4096 bytes per URI.
- Each event line fits in 8 MiB including LF after escaping. Flat output
  allows 1024 fields including metadata. A path or key fits in 1024
  bytes before a duplicate suffix.
- For each flat event, add the bytes of its quoted JSON keys, including
  metadata, suffixes and escapes. The limit is 16 times the length of
  its byte account span. Spans are disjoint, so the keys in one chunk
  fit in 1 MiB. Values, punctuation between fields and the account are
  separate. An earlier event cannot spend this allowance.
- If the keys do not fit, no part of the line is emitted. The account
  gives the offset and `flat key budget of the record`. The trailer
  counts only emitted records. Its status and the process status are 1
  unless an I/O error takes precedence. This includes requested slack
  events. Use `--jsonl` to avoid the flat limits. See `key_edge` and
  `separate_keys` in [the tests](../tests/hostile.py).
- Up to eight workers stage at most 512 KiB per chunk, with at most
  24 chunks in flight. A larger batch is decoded again in order.

## What we rely on

- The AnTT checker, Rattle compiler and runtime have to implement their rules. A build without proofs can accept changes that break a contract.
- The definitions in `specs/` have to model the intended part of EVTX. A shared mistake in code and definition can pass.
- Linux and storage must supply stable bytes and report errors. The program takes no snapshot. Changes of the same length can go unnoticed.
- Your shell creates output files and controls access to them. Check the exit status of the whole pipeline. Losing power or stopping the reader can leave a valid-looking prefix.

## What we do not promise

- Status 0 is no proof that nobody touched the log. Whoever can write the file can remove an event and repair the rest. Compare with an independent copy or forwarded events.
- Recovery is incomplete. Keep the input and check the [account](json.md). Compare `--recover` with `evtx_dump --recover-records` for unused space, and see `evtx_dump --messages` for provider text.
- The [offline profile](binxml.md) can disagree with Windows. Check important values against Windows and the original bytes. Overview times use the first 19 characters of a timestamp of the expected shape, with the record header as fallback. They are not date validation.
- Memory, time and total output can run out. Limit resources and keep partial results separate. A marker can occur literally in the input. Prefer JSON when XML would change a value.
