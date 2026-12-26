# Event lines

Read UTF-8, split at byte 10, parse each JSON object once. The two streams
have different purposes. Read stdout for events. Keep stderr for coverage
and errors. Set --account-json for machine-readable stderr. Always check
the exit code. An error can coexist with useful output.

## Flat input to Sigma

Run `evtx --sigma --account-json FILE...`. One object per projected record.
For example, in samples/windows in omerbenamram/evtx v0.18.0, record 45 of
the generated Windows log gives these fields on one line.

```json
{"__file":"types.evtx","__offset":"26072","__id":"45","__written":"2026-10-29T23:45:11.7152207Z","Provider_Name":"EvtxTypes-Provider","Provider_Guid":"{b6e3f0a1-7c2d-4e5f-8a9b-0c1d2e3f4a5b}","EventID":7,"Version":"0","Level":"4","Task":"0","Opcode":"0","Keywords":"0x8000000000000000","TimeCreated_SystemTime":"2026-10-29T23:45:11.7152207Z","EventRecordID":"45","Correlation_ActivityID":"{e5476f3d-2ee8-0001-399a-85f6fe67dd01}","Execution_ProcessID":"8728","Execution_ThreadID":"3664","Channel":"EvtxTypes-Provider/Operational","Computer":"runnervmdaln5","Security_UserID":"S-1-5-21-3776380004-1005456608-3524014338-500","Label":"0x01d1d94457579612","FILETIME":"2016-07-08T18:12:51.6816402Z"}
```

* Use exact keys. Treat System/EventID as an unsigned 16-bit integer.
  Every other field is text. No implicit number, boolean or null conversion.
  A missing value and an empty string are different.
* System child text uses the element name. Attributes use an underscore,
  as in Provider_Name. Use EventRecordID for rules. __id is the physical
  record ID and can differ. __written is the record header time in UTC.
  Join __file and __offset to file and start on the account.
* EventData/Data with a nonempty Name uses that name exactly. Number the
  unnamed ones Data[0], Data[1] and so on in encounter order. Binary data
  uses uppercase hex, two digits per byte, with no prefix. EventData/Binary
  has key Binary.
* Keep nested paths such as UserData.Session.User and
  UserData.Session.@Code. Use the same convention for other top-level
  sections. Keep direct text in order. Omit namespace declarations.
* A duplicate key, including a clash with reserved metadata or a System
  field, refuses the projection for that record. No last value wins.
  Data names starting with __ are reserved, even when unused.
  Read the ordered tree to retain all occurrences. A refusal appears in
  the account and causes status 1. Keep provenance out of keyword matching.

## Ordered tree

The default, also --jsonl, has file, offset, id and written as strings and
tree as an object. An element has name, attributes (ordered pairs of text)
and children (text or another element). For example, a minimal record is

```json
{"file":"sample.evtx","offset":"4608","id":"1","written":"1970-01-01T00:00:00.0000000Z","tree":{"name":"Event","attributes":[],"children":["ok"]}}
```

## Account

Each span has file, kind, start and end. Offsets are decimal strings in
bytes from the start of the file. End is exclusive. Kinds are file-header,
chunk-header, record, partial, zero and unreadable. An ID accompanies a framed
candidate. An unreadable span has at and reason. Independent diagnostics
have kind error or info, file, at and reason, without start or end.
An event output failure invalidates stdout. The reader continues the
account when stderr still works. A failed account stream can lose spans.
Use a separate source ID if a path refers to different acquisitions.

## Partial recovery

The ordered stream adds a top-level boolean `"partial":true` on a
recovered event. The matching account kind is `partial`. It carries an
ID, span, fault location and reason. Exit status is 1. XML uses a leading
`<!-- partial -->` comment. Many XML parsers discard comments. Join lines
to record and partial spans in order before filtering. Do not identify
repairs by searching the text for underscores or brackets. Real data
can contain the same characters.

Sigma stays strict. It emits no partial events. Its account keeps those
ranges unreadable. A torn frame and the gap before the verified suffix
can share a single unreadable span there.
