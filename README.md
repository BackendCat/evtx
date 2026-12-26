# evtx

Read Windows event logs on Linux. Start with `evtx --summary Logs` for one
row per file. Use `--account-json` to trace a finding to its bytes.

[![proved build](https://github.com/BackendCat/evtx/actions/workflows/proved.yml/badge.svg)](https://github.com/BackendCat/evtx/actions/workflows/proved.yml)
[![platform: x86-64 Linux](https://img.shields.io/badge/platform-x86--64%20Linux-e9a93c)](#install)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

## Example

Fox-IT removed an event and fixed the checksums. It still shows up at byte 74288.
Its fields match the earlier copy. Look for `__hidden`.
The record that covers it has unexplained bytes and carries `__partial`.

<!-- script -->
```bash
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.2.0/evtx-0.2.0-linux-x86_64.tar.gz
tar -xf evtx-0.2.0-linux-x86_64.tar.gz
PATH=$PWD/evtx-0.2.0-linux-x86_64:$PATH
curl -fLO https://raw.githubusercontent.com/fox-it/danderspritz-evtx/5e0adbee6d06bf640133815e8a21b37a371281d2/examples/pre-Security.evtx
curl -fLO https://raw.githubusercontent.com/fox-it/danderspritz-evtx/5e0adbee6d06bf640133815e8a21b37a371281d2/examples/post-Security.evtx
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
What each byte is, on stderr. Look for DAMAGE:
  evtx --account FILE...
```
<!-- status 1 -->

Read the hidden event with `jq`.

<!-- script -->
```bash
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

Event 4616 says that the clock was changed. `pre-Security.evtx` still has it in its place.

## Install

For x86-64 Linux, without dependencies.

```sh
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.2.0/evtx-0.2.0-linux-x86_64.tar.gz
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.2.0/evtx-0.2.0-linux-x86_64.tar.gz.sha256
sha256sum -c evtx-0.2.0-linux-x86_64.tar.gz.sha256 && tar -xf evtx-0.2.0-linux-x86_64.tar.gz
sudo install evtx-0.2.0-linux-x86_64/evtx /usr/local/bin/
```

To check who built it, run `gh attestation verify evtx-0.2.0-linux-x86_64.tar.gz --repo BackendCat/evtx`.

## A folder of logs

Work on a copy of `C:\Windows\System32\winevt\Logs`. Write elsewhere. Redirecting onto a log erases it.

| Command | What you get |
|---|---|
| `evtx Logs` | Number of events, times (UTC) and damage. Reads every `.evtx` file, also in folders below. |
| `evtx --summary Logs` | Record gaps, clock reversals, clear notices and time bounds. [Reading the table](docs/triage.md). |
| `evtx --recover --flat Logs` | Include slack. Old copies can belong to other logs. |
| `evtx --carve --flat cut.bin` | Search for chunks without a file header. |
| `evtx --flat Logs` | One JSON object per event, for `jq` and rules. |
| `evtx --json Logs` | The same as a tree, in order. |
| `evtx --xml Logs` | One XML document per line. |
| `evtx --account Logs` | What each byte of each file is, on stderr. `--account-json` is for programs. |

`hidden` means outside the record chain. `partial` means damaged or repaired. [Both can apply](docs/json.md).

Run rules with [sigma-hits](https://github.com/BackendCat/sigma-hits).

```sh
evtx --flat Logs | sigma-hits --windows sigma/rules/windows
```

The last line of `--flat` counts the events. [Without it](docs/json.md#end-of-a-flat-stream) the output is incomplete.

## What the status means

| Status | Meaning |
|---|---|
| 0 | No damage was found. **That is no proof that nobody touched the log.** |
| 1 | Damage. Events can be missing or changed. What could be read was written. |
| 2 | A file could not be read, the output could not be written, or the call was wrong. |

Whoever can write the file can also remove an event and leave no trace. Compare with a copy that they could not reach, such as forwarded events or a backup.

## Other readers

[evtx_dump](https://github.com/omerbenamram/evtx) is faster and adds message
text. [danderspritz-evtx](https://github.com/fox-it/danderspritz-evtx)
specializes in removed events. [Compare recovery on public files](docs/triage.md#other-readers).

## Guarantees

In a proved [Rattle](https://github.com/anthropics/rattle) build, header,
chunk and slack partitions cover their inputs without gaps or overlaps.
[Proofs and tests](docs/guarantees.md) distinguish these local guarantees from
the CLI checks on file offsets, decoding and output.

## Limits

- On one Linux builder the overview of a 4 GB log made by repeating a Security log block took 18 seconds and 6 MiB of memory. JSON Lines took 19 seconds and 13 MiB with output discarded.
- No live logs, no old `.evt` files, no message texts.
- An attacker's log can fill your disk. In our tests 1 MiB made 1 GB of output, in up to 4 seconds. Set limits. Memory stayed under 100 MB.
- An event of more than 8 MiB is left out and reported.
- Rattle is a research preview. Nobody has audited this program.

## Documentation

- [Fields, values, account and reasons](docs/json.md)
- [What evtx promises](docs/guarantees.md)
- [The format](docs/design.md), [one event](docs/binxml.md)
- [How to build, prove and test](CONTRIBUTING.md)
- [Logs that an attacker wrote](SECURITY.md)

Did it find something, or miss something? [Tell us](https://github.com/BackendCat/evtx/issues)

## License

[MIT](LICENSE). The archive has the [licenses of others](THIRD_PARTY.md).
