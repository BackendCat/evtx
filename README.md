# EVTX reader draft

Read regular files on x86-64 Linux. Run one of these commands.

    evtx --account-json System.evtx Security.evtx >events.jsonl 2>account.jsonl
    evtx --xml -- System.evtx >events.xml-lines 2>account.txt
    evtx --sigma --account-json Security.evtx >flat.jsonl 2>account.jsonl

Keep both streams and the exit status. Status 1 can accompany useful events.
An unreadable range, inconsistent metadata, output refusal or I/O failure
sets this status. A dirty flag or declared absence of checksums alone is
informational. Flags lie outside the checksums.

Read records in physical order. Each XML line is an independent document.
Each JSON line is an object. Split on LF bytes. See [event and account
fields](docs/json.md) and [reading order](docs/design.md). Use the ordered
tree for storage. Use the flat projection for a selected Sigma stream.
Recovered events have partial=true in JSON or a leading
`<!-- partial -->` comment in XML. Check the matching partial span for a
fault offset and reason. XML parsers may discard comments. Sigma skips
these events. Preserve the input files. Neither mode renders message DLLs.

## Reading an account

A span includes its start and excludes its end. A valid
record frame can survive damaged chunk metadata. Check the whole chunk
before using its records. After a broken length, the reader can resume at
a suffix verified back from the live end. The account marks this boundary.
A nonzero slack span starts at the declared free offset. Its fault points
to the earliest nonzero byte there. Many original Windows logs have such spans.
They are outside the data CRC. No events are carved from them.

An account describes the bytes actually read. Check its final end against
the original size. Treat a failed input or output stream as incomplete.
Paths must be UTF-8. Read stable copies. The checks cannot detect a live
rewrite that preserves file size, or establish that no event was removed.

## Scope

The native Rattle targets //:framing, //quoting and //document have
AnTT contracts. They cover frame checks, spans, CRC recurrence, escaping,
template lookup, descriptor ranges, substitution selection, dependency
decisions and ordered XML and JSON tree output. See the [BinXML rules and
limits](docs/binxml.md) for the expansion model and proof boundary.
The full path from record bytes to events has no end-to-end proof.
The //cli:evtx command uses //binxml. Tests cover token dispatch, value
conversion, recovery, projection, worker order and file I/O.

BinXML uses MS-EVEN6 value types. ANSI means Windows-1252. A pointer
array uses 8-byte items if its length permits them, otherwise 4. Irregular
Boolean words and arrays retain signed decimal values. XML-valued fields
are text. NULL has no rendered payload. The record span includes its sized
substitutions and alignment bytes. Processing instructions, bad Unicode,
unknown tokens and binary arrays without item lengths give diagnostics.

Per record, depth is limited to 64. Expansion charges at most 65536 steps
and 2 MiB of input. A line may use at most 8 MiB. At most 256 attributes
per element and 256 active namespace declarations are accepted. Namespace
values are limited to 4096 bytes. The Sigma projection allows 1024 fields
and 4096 bytes per key, including metadata.
