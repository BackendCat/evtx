# evtx

Find damaged, hidden or missing Windows events on Linux or macOS.

[![proved build](https://github.com/BackendCat/evtx/actions/workflows/proved.yml/badge.svg)](https://github.com/BackendCat/evtx/actions/workflows/proved.yml)
[![Linux and macOS](https://img.shields.io/badge/platform-Linux%20%7C%20macOS-e9a93c)](#install)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

## Example

Fox-IT copied the log before editing and after shutdown. The latter hides record 105 at byte 74288.

<!-- script -->
```bash
curl -fLO https://github.com/BackendCat/evtx/releases/download/v1.0.1/evtx-1.0.1-linux-x86_64.tar.gz &&
tar -xf evtx-1.0.1-linux-x86_64.tar.gz &&
PATH=$PWD/evtx-1.0.1-linux-x86_64:$PATH &&
curl -fLO https://raw.githubusercontent.com/fox-it/danderspritz-evtx/5e0adbee6d06bf640133815e8a21b37a371281d2/examples/pre-Security.evtx &&
curl -fLO https://raw.githubusercontent.com/fox-it/danderspritz-evtx/5e0adbee6d06bf640133815e8a21b37a371281d2/examples/post-Security.evtx &&
evtx pre-Security.evtx post-Security.evtx
```

<!-- output -->
```text
250 events in 2 files, from 2017-12-13 14:48:10 to 2017-12-13 15:12:27 UTC

    events  first (UTC)          last (UTC)           file
       127  2017-12-13 14:48:10  2017-12-13 15:12:27  DAMAGED post-Security.evtx
       123  2017-12-13 14:48:10  2017-12-13 14:58:29  pre-Security.evtx

DAMAGE in 1 file. Events can be missing or changed there:
  post-Security.evtx
    byte 74280: an event is followed by hidden bytes. Tools that delete events leave this (8 bytes)
    byte 74288: a record covers another event. Look for __hidden in --flat (960 bytes)

Notes:
  2 files: old bytes behind the last event of a block
  1 file: the header has a flag that this program doesn't know

The events, one JSON object on each line:
  evtx --flat FILE...
Missing numbers, clock steps and clear notices, one row for each file:
  evtx --summary FILE...
What each byte is, on stderr. Look for DAMAGE:
  evtx --account FILE...
```
<!-- status 1 -->

Bash with `pipefail` keeps status 1 for damage through `jq`.

<!-- script -->
```bash
set -o pipefail
evtx --flat post-Security.evtx 2> summary.txt |
  jq 'select(.__hidden == "true") | {EventRecordID, EventID, PreviousTime, NewTime, ProcessName}'
```

<!-- output -->
```json
{
  "EventRecordID": "105",
  "EventID": 4616,
  "PreviousTime": "2017-12-13T14:56:42.2051179Z",
  "NewTime": "2017-12-13T14:56:42.0800000Z",
  "ProcessName": "C:\\Windows\\System32\\oobe\\msoobe.exe"
}
```
<!-- status 1 -->

Event 4616 says that the clock was changed. `pre-Security.evtx`, copied before, still has it in its place.

## Are events missing?

`evtx --summary Logs` lists gaps, clock changes, clear notices and the first and last numbers and times per file.
[Read the examples](docs/triage.md). In 200 of 546 healthy logs the clock goes back at least once.
A careful edit can leave no trace.

## Install

Proved on x86-64-v3 Linux.
[Mac, ARM Linux and older PCs](docs/portable.md) have optional `-unproved` downloads.
Unproved means this build lacks Rattle's compiler proof.
After `gh auth login`, [set `file`](docs/portable.md#download-and-check) and run
`gh attestation verify "$file" --repo BackendCat/evtx --source-ref refs/tags/v1.0.1 --signer-workflow BackendCat/evtx/.github/workflows/unproved.yml`.

### Proved build

No dependencies.

```sh
curl -fLO https://github.com/BackendCat/evtx/releases/download/v1.0.1/evtx-1.0.1-linux-x86_64.tar.gz &&
curl -fLO https://github.com/BackendCat/evtx/releases/download/v1.0.1/evtx-1.0.1-linux-x86_64.tar.gz.sha256 &&
sha256sum -c evtx-1.0.1-linux-x86_64.tar.gz.sha256 && tar -xf evtx-1.0.1-linux-x86_64.tar.gz &&
sudo install evtx-1.0.1-linux-x86_64/evtx /usr/local/bin/
```

Check with `gh attestation verify evtx-1.0.1-linux-x86_64.tar.gz --repo BackendCat/evtx`.

## A folder of logs

Copy `C:\Windows\System32\winevt\Logs`. Write elsewhere. Redirecting onto a log erases it.

Scans skip linked folders. Name them directly.

| Command | What you get |
|---|---|
| `evtx Logs` | Counts, UTC times and damage for `.evtx` files below Logs. |
| `evtx --summary Logs` | Gaps, clock changes and clear notices per file. |
| `evtx --recover --flat Logs` | Old records in unused space (`__source` `slack`), possibly duplicates or from other logs. |
| `evtx --carve --flat cut.bin` | Search for chunks without a file header. |
| `evtx --flat Logs` | One JSON object per event, for `jq` and rules. |
| `evtx --json Logs` | The same as a tree, in order. |
| `evtx --xml Logs` | One XML document per line. |
| `evtx --account Logs` | Byte ranges on stderr. Programs can use `--account-json`. |

`__hidden` marks an event found inside another one, `__partial` a damaged or repaired one. [Both can apply](docs/json.md#origin-and-completeness).

Run rules with [sigma-hits](https://github.com/BackendCat/sigma-hits).

```sh
evtx --flat Logs | sigma-hits --windows sigma/rules/windows
```

The last line of `--flat` counts the events. [Without it](docs/json.md#end-of-a-flat-stream) the output is incomplete.

## What the status means

| Status | Meaning |
|---|---|
| 0 | No damage was found. **That is no proof that nobody touched the log.** |
| 1 | Damage or omitted events. For flat limits try `--jsonl`. |
| 2 | I/O error, usage error, unresolved link or skipped folder link. |

Edits can leave no trace. Compare with protected backups or forwarded events.

## Other readers

[evtx_dump](https://github.com/omerbenamram/evtx) adds messages via `--messages PATH` or
matching `--mta FILE`. Speed varies. [danderspritz-evtx](https://github.com/fox-it/danderspritz-evtx)
specializes in removed events. [Compare recovery on public files](docs/triage.md#other-readers).

## Use it as a library

In a [Rattle](https://github.com/anthropics/rattle) build, `framing::header` accounts for each input byte exactly once.
The same [coverage guarantee](docs/guarantees.md) applies to chunk and slack partitions.
The proof covers the supplied slice. Your code selects the bytes and handles errors.
See the [1.x contract](docs/stable.md) for framing and `--flat-v1`. [Build this example](docs/library.md).

In `MODULE.bazel`

```python
bazel_dep(name = "rattle")
bazel_dep(name = "evtx")
```

In `src/main.rs`

```rust
fn main() {
    for (start, end, kind) in framing::header(b"ElfFile") {
        println!("{start}..{end} short={}", kind == framing::SHORT_FILE);
    }
}
```

## Limits

- No live logs, no old `.evt` files, no message texts.
- An attacker's log can fill your disk: the output can be hundreds of times larger than the log. [Set limits](SECURITY.md).
- Oversized events or [flat keys](docs/guarantees.md#resource-limits) are reported. Check status 1 for missing events.
- Rattle is a research preview. Nobody has audited this program.

## Documentation

- [Fields, values, account and reasons](docs/json.md)
- [What evtx promises](docs/guarantees.md)
- [The format](docs/design.md), [one event](docs/binxml.md)
- [How to build, prove and test](CONTRIBUTING.md)
- [Logs that an attacker wrote](SECURITY.md)

[Report an issue](https://github.com/BackendCat/evtx/issues)

## License

[MIT](LICENSE). The archive has the [licenses of others](THIRD_PARTY.md).

AI agents (Claude and Codex) wrote the code, the proofs and the texts. [docs/guarantees.md](docs/guarantees.md) says what is proved, what is tested and what is trusted.
