# EVTX in 1.x

Keep `--flat` or use `--flat-v1`. Both select flat version 1. Save the
producer version, options and exit code beside each capture. An older
program can reject the new spelling. Never retry a failed scan as an
empty one.

## Reading flat version 1

* Read UTF-8 JSON objects separated by LF, including a final LF. Event
  lines begin with the string fields `__file`, `__offset`, `__id` and
  `__written`. Offsets count bytes from zero. A System `EventID` can be a
  number or text. Keep the [field names and projection rules](json.md#flat-events-with---flat),
  including duplicate suffixes. Readers should allow additional fields.
* Check `__partial` and `__hidden` separately. Each is absent or the string
  `"true"`. Even status 0 can include partial events. A hidden event can be
  whole. It has `__source` equal to `covered`. Other sources are `slack`,
  `extra` and `carved`. Ordinary events have no source field.
* Expect one end line per completed invocation, even for no events.
  `{"__end":"evtx","records":2,"status":0}` followed by LF counts two
  events including any marked ones. The writer keeps these three fields
  in this order, without spaces, with decimal integers. No event can
  contain an `__end` key.
* 0 means success, 1 damage, 2 failure. Compare the process status and
  actual event count to the trailer. Help and usage errors start no run.
  Interrupted output can lack a trailer. Keep the input on failure.
  The count cannot detect edits or prove that a log contains all events.

Read 0.2 flat captures the same way. In 0.1 hidden events were partial.
Keep all such marks and use the old account to identify hidden events.
Without provenance or exit status hold the capture for review. See
[tests/stable.py](https://github.com/BackendCat/evtx/blob/v1.0.0/tests/stable.py). EVTX reads Windows logs. It has no
native save file or export importer. Other views, diagnostics and recovery
yield may change. The same log need not render byte for byte the same way.

## Calling the framing library

Use `@evtx//:framing` (alias `@evtx//:evtx`). The call
`framing::header(&[u8])` returns `Vec<(usize, usize, u8)>`. Empty input
gives no spans. Nonempty input gives one span from zero to the exclusive
end of the slice. Supply just the 4096 header bytes. A nonempty short
slice gives `SHORT_FILE`. The [span constants](../src/lib.rt) keep their
names and numeric values, including `STALE` (254).

The proved target keeps `Covers` and `append_block` in
`Rattle.framing.specs`. The latter joins adjacent coverage proofs after
shifting the second block's offsets. Coverage says nothing about the
authenticity of the bytes. Other library calls, CLI internals and generated
proof goals are outside this promise. See [the caller](library.md).
