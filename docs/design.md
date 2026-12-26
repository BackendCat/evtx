# EVTX with a byte account

Run `evtx --jsonl --account-json FILE` on a stable copy. The two streams let you
tell where an event came from and see what lies between events.
See the [guarantees](guarantees.md) for which parts have proofs.

## Contract

For a file of length n, the account is a sequence of nonempty [start,end)
spans. They start at 0, meet without gaps or overlap and end at n. At n=0 the sequence is empty and the header is missing. Labels
are file or chunk metadata, a decoded or partial record, verified zero space, unused slack, or
unreadable bytes with reason and fault offset. Metadata includes checks,
even if failed. Never use an ID or a declared count to stop a scan.
Report an incomplete read separately. Never claim coverage beyond bytes
read. Send the account to stderr, records to stdout. Fail with status 1
on damage and 2 on unaccounted input or I/O failure. See [triage](triage.md)
for the two opt-in scans. Slack recovery subdivides only unused spans
after normal framing. A raw scan uses a sliding 64 KiB window and keeps
51 bytes across reads to recognize headers through the free offset.
Skipped bytes appear in the account. Raw chunks are processed one at a time.

## Reading order

Read little endian. Check ElfFile in 4096 bytes, version, sizes, chunk
numbers, flags and CRC32 over [0,120). Walk physical 65536-byte chunks.
Check ElfChnk, bounds and IDs. CRC32 covers [0,120) then [128,512) for
the header and [512,free) for records. Flag 4 declares absent checksums.
Check 64 name and 32 template chain heads in the header. Offsets are
chunk relative. Keep metadata faults visible alongside readable records.
A record has magic 2a2a0000, size, ID, FILETIME, BinXML and repeated size.
Require forward progress within the chunk. If framing is lost, report
the uncertain region. Check slack for nonzero bytes even after valid CRCs.

BinXML fragments contain elements, attributes, content and template
instances. Read inline or earlier names and definitions, a descriptor
array and sized substitutions. Expand nested fragments with checked
slices, an active definition stack, work budget, depth 64 and 8 MiB
output per record. Reject bad references, cycles and limits at their
offset. See the [BinXML rules](binxml.md) for the exact limits and
the zero-trailer recovery heuristic.

Decode independent chunks in a bounded queue with up to eight workers.
Keep at most three chunks per worker in flight. Stage at most 512 KiB
of event bytes per chunk. If a batch is too large, discard the batch
and read the chunk again on the writer. Publish both streams in physical
order. Check cross-chunk metadata on the writer.

## Record

One ordered tree per record. Each element has a name, ordered attributes
and children (elements or text). Keep duplicate children and mixed text.
Use XML-safe names. Escape text and attributes. Mark scalar repairs
and incomplete events. Preserve the mark in flat fields.
Emit one compact XML event or JSON object per line. JSON carries file,
decimal string offset and ID, written time and the tree. Use the flat
[projection](json.md) for rules. End the flat stream with a count and status. Join by file and offset. Keep values
as text except a numeric System EventID in flat output. No DLL messages. CRCs cannot establish authenticity.

References are the libyal/libevtx EVTX format notes, MS-EVEN6 and
omerbenamram/evtx v0.18.0.
