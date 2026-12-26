# EVTX with a byte account

Build. No new Rattle reader turned up in the register or GitHub search.
In omerbenamram/evtx v0.18.0's seven-event Security_short_selected sample,
replace ten slack bytes at 64500 with "unexpected". Both evtx_dump and
python-evtx 0.8.1 dump seven records, exit 0 and say nothing about the bytes.
Cut one byte off the original and Python silently prints no events. Rust
does report broken signatures and its info command counts trailing bytes.
libevtx counts recovered records. EvtxECmd lists failures and labels recovery.
Chainsaw checks ID and time gaps. Hayabusa logs errors and can carve slack.
None of those reports establishes coverage of every byte in the dump.

## Contract

For a file of length n, the account is a sequence of nonempty [start,end)
spans. The first starts at 0, each starts at the previous end and the last
ends at n. At n=0 the sequence is empty and the header is missing. Labels
are file or chunk metadata, a decoded record, verified zero space, or
unreadable bytes with reason and fault offset. Metadata includes checks,
even if failed. Never use an ID or a declared count to stop a scan.
Report an incomplete read separately. Never claim coverage beyond bytes
read. Send the account to stderr, records to stdout. Fail with status 1
on damage, unaccounted input or I/O failure. No slack carving in this pass.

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
offset. Keep one chunk and one record in memory.

## Record

One ordered tree per record. Each element has a name, ordered attributes
and children (elements or text). Keep duplicate children and mixed text.
Use XML-safe names, escape text and attributes, reject illegal characters.
Emit one compact XML event or JSON object per line. JSON carries file,
decimal string offset and ID, written time and the tree. Sigma should
read that tree and join to the account by file and offset. Never execute
markup from a value. No DLL messages. CRCs cannot establish authenticity.

References are the libyal/libevtx EVTX format notes, MS-EVEN6 and
omerbenamram/evtx v0.18.0 (MIT or Apache-2.0). Only the last may be ported.
