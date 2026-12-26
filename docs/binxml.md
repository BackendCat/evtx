# Reading one event

Use [MS-EVEN6](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-even6/49953b10-acda-4b3d-927d-a1e5398c3370)
sections 2.2.12, 2.2.12.1 through 2.2.12.3 and 3.1.4.7 alongside
this definition. The protocol describes event remoting. EVTX adds
chunk-local pointers, tables and physical framing. A Windows formatter
can also use information outside the file. This is an offline profile.

All integers below are little endian. Ranges are half open. A record
at r with size s supplies [r+24,r+s-4) in one chunk. The account uses
absolute file offsets. Decoder errors use a chunk offset and a reason.
A cursor can point just past its last available byte on truncation.

## From bytes to an ordered tree

| Rule | Reading | Checked definition |
| --- | --- | --- |
| Fragment | Read content in order through 00. Accept the fragment header 0F 01 01 00. Require a single Event root for the outer document. | root and resolved token model in [Expansion](../document/proofs/Expansion.antt) |
| TemplateInstance, 0C | Read 01, a 32-bit ID and a 32-bit definition offset p. Reject calls to active definitions. Inline if p equals the cursor after this pointer. Otherwise require an earlier definition ending before or at this token. | [Template](../document/specs/Template.antt), resolve |
| TemplateDefinition | At p read a link, a 16-byte GUID whose low word of 32 bits matches the ID, then a 32-bit size d. Read [p+24,p+24+d). Require d positive. Resume after the inline definition or at the saved cursor. | definition |
| TemplateInstanceData | At a read count k then k descriptors (size16, type8, zero8). Set x[0] = a+4+4k and x[i+1] = x[i]+size[i]. Slot i owns [x[i],x[i+1]), including when NULL. Resume at x[k]. | [Binding](../document/specs/Binding.antt), bind, Payload, partition |
| Substitution, 0D or 0E | Read a 16-bit index and declared type. Look up that index in this instance. The actual descriptor type controls rendering. A missing index is an error. A NULL adds no text. BinXmlValue (33 decimal) recursively splices a fragment with fresh bindings. | reference, substitute, inside, xml_splice |
| Element, 01 or 41 | Read the dependency WORD inside a template, then byte length and name pointer. FFFF means unconditional. Omit if the dependency slot is NULL. Reject a missing dependency. Check sizes even for suppressed branches. End at 03 or read 02, children, 04. | include, finish and resolved branch model |
| Attributes, 06 or 46 | For 41, read a sized attribute list before the close token. Concatenate parts while bit 40 hex signals continuation. An optional NULL omits the attribute. Retain a present empty string, so missing and empty remain distinguishable. This departs from the recommendation in 2.2.12.2. | omit and ordered attributes |
| Values | Read sized scalars or fixed widths. Read CDATA as text, a character reference as one UTF-16 unit and one of the five predefined entities by name. Reject processing instructions. | Formatter and token dispatch are outside the proofs. |

Check the definition and each name against the caller's window. A name
pointer addresses a link, hash, UTF-16 count, code units and a zero WORD.
Check the hash, XML name, namespace scope and uniqueness of expanded
attribute names. Cache entries are local to an immutable chunk. Recheck
the span and charge for the name on every use.

An array repeats its containing element. Advance the rightmost array
with a remaining item. Restart those to its right. Each nested element
has its own repetition state. String items end at a zero unit. SIDs
carry a count. Use 8-byte pointer items if the slot length permits them,
otherwise 4. Reject binary arrays without item boundaries. Preserve
irregular Boolean arrays as signed words throughout. Empty arrays
supply a NULL item. This array policy is implemented in
[template.rs](../binxml/src/template.rs).

See [value.rs](../binxml/src/value.rs) for scalar spellings. The profile
uses Windows-1252 for ANSI and marks its high bytes, decimal numbers, round-trip float text,
lowercase hex with 0x for pointers and hex integers, and contiguous
uppercase hex for binary. Keep signed Boolean words other than 0 and 1.
Render FILETIME as unsigned ticks since 1601 in UTC, with seven fraction
digits and at least four year digits. Keep XML-valued strings as text.
These choices preserve information that a display formatter may discard.

## Document and refusal

[Lib.antt](../document/specs/Lib.antt) defines a forest of siblings.
Text emits its escaped bytes. A tag emits its opening name and ordered
attributes, its children, then its closing name. Append later siblings.
Use explicit closing tags even for empty elements. Escape ampersand,
angle brackets, quotes, tab, CR and LF in text and attribute values.
Names are already validated at this boundary.

The native [implementation](../document/src/lib.rt) takes the actual
CLI tree. A partial document includes the partial comment. The CLI adds any source comment separately. If the
document length is below 8388608, line returns exactly those bytes
and LF. Otherwise it returns false and an empty buffer. The caller
reports the record offset and output limit. Execution can stop in
mid-entity expansion once the limit is reached. An escaped byte takes
at most eight bytes including a mark like `[U+0001]`. The checked bound on unfinished XML at helper
returns is 8388615 bytes. This counts length, excluding spare capacity.

In `--jsonl` the caller supplies the metadata prefix
through the opening of the tree field. The checked json_line appends
the ordered tree, closing brace and LF. A node has name, attributes
and children, in that order. Attribute pairs and children retain the
encounter order. The function succeeds exactly when the complete line
fits in 8388608 bytes. Failure clears the buffer. While writing the
tree the checked helper can return up to 8388622 bytes. See the
[JSON format](json.md) for the envelope and the flat projection.

A record can lie in the nonzero bytes behind the outer end token of another.
Decode it too if it has the signature and a size that fits, and mark it. Its
last size belongs to the outer record. Go on behind it in the same way.

Structural failures are refusals. A valid document with an anomalous
outer tail, a repairable scalar or a missing repeated record length can
instead yield a [marked event](json.md). Reject nonzero conflicting
lengths in live frames. For a covered event see [recovery](triage.md#recovery). Never cross the verified suffix. On a zero trailer, if the
next 4096-byte boundary after the BinXML start begins zeros through the
trailer, treat that tail as lost. This is a heuristic. Keep complete text
units before the inferred cut. Use [missing] for lost data. An erased
type cannot establish NULL. Preserve dependent structure as uncertain.
JSON preserves controls. XML marks forbidden characters as `[U+0001]`
and similar names. Replace unpaired surrogate units with U+FFFD. Preserve all eight words of an invalid
SYSTEMTIME. Preserve a fault offset and reason. Keep the source bytes
for further examination. Keep the partial mark in flat output.

## Bounds and proof boundary

* In AnTT, expand takes a resolved graph, structural fuel and credit g.
  Each visit consumes fuel on descent and one credit. Each UTF-8 byte,
  node and attribute retained costs another credit. Siblings share the
  remainder. This terminates for all inputs, including cyclic graphs.
  A result is a fault with position and reason, or a forest using at most
  g logical units. Its XML uses at most 8g bytes. Both hold for any
  chosen input budget g(n). An offset alone does not identify an
  expansion. The table is an argument to each token lookup.
* The CLI charges input, with 65536 steps and 2097152 charged bytes per
  record. The shared chunk budget is 524288 steps and 8388608 charged
  bytes. Covered and slack records share a quarter of that, apart from the rest.
  The CLI limits depth to 64 and chunks to 65536 bytes. Each repeated
  element costs another step. Each definition call charges its table and
  payload. Each selected scalar, name and nested fragment costs its input
  again. The checked charge operation subtracts both amounts or neither.
  The proof does not verify placement of every charge.
* A conservative storage estimate for the CLI tree is
  4 times the byte budget plus 512 times the step budget, in logical
  units as above. Names and strings need at most three UTF-8 bytes per
  input byte. Hex needs two. A scalar step also covers fixed formatting,
  including subnormal doubles, or a repair marker. Tags and attributes
  have charged names. There are at most 64 active instance tables of at
  most 16383 entries each. This is a code review bound, not a heap or
  stack theorem. It excludes allocator overhead and transient copies.
* For n file bytes the event stream has at most floor(n/28) lines of at
  most 8388608 bytes each. Every emitted event consumes a distinct frame
  of at least 28 bytes. The account is separate and includes paths.
  Up to eight workers and a writer hold local decoding state. At most
  24 chunks wait in the queue or workers together. Each stages at most
  524288 event bytes. Larger chunks are rendered again in order by the
  writer, one record at a time.

The graph assumes resolved names, attributes, array items and scalar
text. It models included content. The byte reader also checks suppressed
content. The native proofs cover instance windows, binding, selection,
dependency and omission decisions, appending or suppressing each
completed element, single Event root recognition, charging, ordered XML
and JSON tree output and their size gates. They do not compose into
a theorem about the full parser. Token dispatch, array iteration,
Unicode and scalar conversion, recovery,
JSON metadata, flat fields, terminal escaping, scheduling and I/O rely
on code review and tests. The last filter escapes DEL, C1 and selected
Unicode controls and replaces U+FFFE and U+FFFF in XML. The CLI checks
the 8 MiB line limit again after this filter.
