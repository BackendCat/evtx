# evtx

Need to read a damaged Windows event log (`.evtx`) on Linux?
evtx by BackendCat marks unreadable bytes and flags hidden events it finds.

In a proved [Rattle](https://github.com/anthropics/rattle) build, the ranges in each header or chunk have no gaps or overlaps.
Tests cover recovery of hidden events.

[![proved build](https://github.com/BackendCat/evtx/actions/workflows/proved.yml/badge.svg)](https://github.com/BackendCat/evtx/actions/workflows/proved.yml)
[![platform: x86-64 Linux](https://img.shields.io/badge/platform-x86--64%20Linux-e9a93c)](#install)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

## Example

Fox-IT removed an event and fixed the checksums. It still shows up at byte 74288.
Hidden events are marked `partial` even when whole.

```text
$ evtx post-Security.evtx
    byte 74288: a whole event is hidden there, probably a removed one. --flat shows it, marked partial (960 bytes)
```

Try both logs below.

<!-- script -->
```bash
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.1.0/evtx-0.1.0-linux-x86_64.tar.gz
tar -xf evtx-0.1.0-linux-x86_64.tar.gz
PATH=$PWD/evtx-0.1.0-linux-x86_64:$PATH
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
    byte 74288: a whole event is hidden there, probably a removed one. --flat shows it, marked partial (960 bytes)

Notes:
  2 files: old bytes behind the last event of a block
  1 file: the header has a flag that this program doesn't know

The events, one JSON object on each line:
  evtx --flat FILE...
What each byte is, on stderr. Look for DAMAGE:
  evtx --account FILE...
```
<!-- status 1 -->

Read the hidden event with `jq`:

<!-- script -->
```bash
evtx --flat post-Security.evtx 2> summary.txt |
  jq 'select(.__offset == "74288") | {EventRecordID, EventID, PreviousTime, NewTime, ProcessName}'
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
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.1.0/evtx-0.1.0-linux-x86_64.tar.gz
curl -fLO https://github.com/BackendCat/evtx/releases/download/v0.1.0/evtx-0.1.0-linux-x86_64.tar.gz.sha256
sha256sum -c evtx-0.1.0-linux-x86_64.tar.gz.sha256 && tar -xf evtx-0.1.0-linux-x86_64.tar.gz
sudo install evtx-0.1.0-linux-x86_64/evtx /usr/local/bin/
```

To check who built it, run `gh attestation verify evtx-0.1.0-linux-x86_64.tar.gz --repo BackendCat/evtx`.

## A folder of logs

Work on a copy of `C:\Windows\System32\winevt\Logs`. Write results elsewhere: `>` onto a log erases it.

| Command | What you get |
|---|---|
| `evtx Logs` | Number of events, times (UTC) and damage. Reads every `.evtx` file, also in folders below. |
| `evtx --flat Logs` | One JSON object per event, for `jq` and rules. |
| `evtx --jsonl Logs` | The same as a tree, in order. |
| `evtx --xml Logs` | One XML document per line. |
| `evtx --account Logs` | What each byte of each file is, on stderr. `--account-json` is for programs. |

An event marked `partial` has a lost or doubtful value, or was hidden. The account says why. [Fields, values and reasons](docs/json.md).

To run detection rules, pipe into [sigma-hits](https://github.com/BackendCat/sigma-hits):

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

## Compared to

- **[evtx_dump](https://github.com/omerbenamram/evtx)** is faster. It also reads old events from unused space and disk images, and adds Windows' message texts. It reports events that it can't read, but nothing about the example above.
- **[danderspritz-evtx](https://github.com/fox-it/danderspritz-evtx)** also restores what `eventlogedit` removed, and nothing else.
- **[Hayabusa](https://github.com/Yamato-Security/hayabusa)** runs thousands of rules and makes a timeline.
- **[python-evtx](https://github.com/williballenthin/python-evtx)** is a library for Python.

On 44,588 events of 23 public logs, 338,287 of 338,354 values were the same as in evtx_dump. [The others](docs/json.md#how-values-are-written) are spelled differently, or one of the two can't show them.

## Guarantees

Rattle is a Rust-like language. In a build with proofs:

- The ranges of a block follow each other without a gap or an overlap.
- The framer keeps [well-framed records at a span start](docs/guarantees.md#find-gaps) within the declared bounds.
- When a checksum or size is called wrong, it is wrong.

Decoding values, joining blocks, files and statuses are tested, not proved. [Each promise and what holds it](docs/guarantees.md).

## Limits

- On one Linux builder the overview of a 4 GB log made by repeating a Security log block took 18 seconds and 6 MiB of memory. JSON Lines took 19 seconds and 13 MiB with output discarded.
- No live logs, no old `.evt` files, no message texts.
- An attacker's log can fill your disk: in our tests 1 MiB made 1 GB of output, in up to 4 seconds. Set limits. Memory stayed under 100 MB.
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
