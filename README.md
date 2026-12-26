# evtx

Read Windows event logs on Linux and find the byte ranges that could not be read.

[![Rattle at commit 3237c14](https://img.shields.io/badge/Rattle-3237c14-5cc8b8)](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56)
[![platform: x86-64 Linux](https://img.shields.io/badge/platform-x86--64%20Linux-e9a93c)](#install)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

The x86-64 Linux [download](#install) runs without a separate runtime.
It opens inputs for reading. The Rust crate [evtx](https://github.com/omerbenamram/evtx)
ships a different command, `evtx_dump`.

## Example

On a test machine someone removed an event and repaired the checksums.
With [these two public logs](https://github.com/fox-it/danderspritz-evtx/tree/5e0adbee6d06bf640133815e8a21b37a371281d2/examples)
and `jq`, you can find the suspicious bytes and see which account was created.

```text
$ evtx post-Security.evtx
126 events in 1 file, from 2017-12-13 14:48:10 to 2017-12-13 15:12:27 UTC
...
DAMAGE in 1 file. Events can be missing or changed there:
  post-Security.evtx
    byte 74280: an event is followed by hidden bytes. Tools that delete events leave this (968 bytes)
...
$ evtx --flat post-Security.evtx | jq -r 'select(.EventID==4720)|.TargetUserName'
John
$ evtx pre-Security.evtx | grep damage
No damage detected. A log can be edited without leaving a trace.
```

The first two reads return **1**. John comes from a surviving event.
The extra bytes alone cannot tell you what was removed. The example
shows excerpts of stdout. The flat dump also sends a summary to stderr.

## Install

Download into an empty directory. Check the checksum before unpacking.

```sh
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.1.0/evtx-0.1.0-linux-x86_64.tar.gz
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.1.0/evtx-0.1.0-linux-x86_64.tar.gz.sha256
sha256sum -c evtx-0.1.0-linux-x86_64.tar.gz.sha256 && tar -xf evtx-0.1.0-linux-x86_64.tar.gz
evtx-0.1.0-linux-x86_64/evtx --help
```

Use the extracted `evtx` on your PATH. To verify the GitHub build, run
`gh attestation verify evtx-0.1.0-linux-x86_64.tar.gz --repo BackendCat/evtx`.

Rattle is a language with machine-checked proofs. Building from source needs
Rattle `3237c1496bb7566637d2bacf51c67d8c984d4e56` and Bazel.
See [CONTRIBUTING.md](CONTRIBUTING.md).

## A folder of logs

Work on a stable copy of `C:\Windows\System32\winevt\Logs`. Keep results in
a new private directory outside the copy. Redirecting into a log can erase it.

| Command | Result |
|---|---|
| `evtx Logs` | Counts, UTC time ranges and damage. Searches folders below Logs for names ending in `.evtx`, ignoring case. |
| `evtx --flat Logs` | One JSON object per event, then one final count and status. |
| `evtx --jsonl Logs` | The ordered tree, record ID, source path and byte offset. |
| `evtx --xml Logs` | One document per line. XML marks a forbidden character as `[U+0001]` or similar. JSON preserves it as an escape. |
| `evtx --account Logs` | A byte account on stderr. Look for `DAMAGE`. Use `--account-json` for programs. |

For rules use `evtx --flat FILES | sigma-hits --windows RULES`. In Bash set
`set -o pipefail` so a failed read reaches the caller. The last flat line
looks like `{"__end":"evtx","records":126,"status":1}`. Check the count and
status. A missing [end line](docs/json.md#end-of-a-flat-stream) means
the stream is incomplete.

Keep the account beside the events. For example, run
`evtx --flat --account-json Logs > events.jsonl 2> account.jsonl`.
Use the file and offset to match the two. An event marked `partial` has a
repair, an incomplete value or unexpected bytes. The account says why.

- **0** means no damage detected. Old bytes in unused space, a stale
  header or a marked value repair can still give notes.
- **1** means damage or an event left out. Other events can still be useful.
- **2** means the call or an I/O operation failed. Either stream may be incomplete.

## Compared to

- [evtx_dump](https://github.com/omerbenamram/evtx) is faster on large dumps
  in local tests. It can recover old records from unused space and add
  Windows message text from provider files.
- [Hayabusa](https://github.com/Yamato-Security/hayabusa) runs detection rules.
  [python-evtx](https://github.com/williballenthin/python-evtx) gives Python
  programs direct access to records.

All four saw 126 events in the edited example. Use this reader when you
also need the position and length of the unexpected bytes.

## Guarantees

In a build with proofs, AnTT checks that the framer covers the supplied
header and each chunk without gaps or overlap. A candidate record has a
signature and matching sizes. The [definitions](specs/Lib.antt) say what
the fault codes mean.

Selecting the next chunk, decoding values and writing files rely on tests.
For example, a wrong file offset could survive a proof about a single chunk.
See [the promises and their checks](docs/guarantees.md).

## Limits

- Compare with forwarded logs. A writer can remove events without a trace.
- Use offline `.evtx` copies. Live logs, old `.evt` files, provider messages
  and carving in free space are outside this reader.
- An event over 8 MiB of output or over a decoding budget is left out with
  damage. Total output can fill a disk. Memory can run out.
- The checker, compiler and runtime are trusted. Builds without proofs skip
  the checks above. Rattle is a research preview.

## Documentation

- [Fields, account and reasons](docs/json.md)
- [File layout](docs/design.md) and [event decoding](docs/binxml.md)
- [Changes](CHANGELOG.md) and [security reports](SECURITY.md)

## License

[MIT](LICENSE). See [third-party notices](THIRD_PARTY.md).
