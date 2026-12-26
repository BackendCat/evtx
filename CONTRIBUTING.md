# Contributing

Please discuss changes to a contract, specification, exit status or output
field before changing code. Include a small test that fails on the old
version. Use public or synthetic logs. See [SECURITY.md](SECURITY.md)
before reporting a security problem.

## Build and check

Use x86-64 Linux, Bazelisk as `bazel`, a C compiler, Python 3.14, jq, Git,
curl and the usual GNU tools. Follow the [prebuilt compiler instructions](https://github.com/BackendCat/rattle-prebuilt#on-your-computer)
for Rattle `3237c1496bb7566637d2bacf51c67d8c984d4e56`. Put the upstream
tree at `.cache/upstream` with the compiler at `rattle/build/rattle`
inside that tree. See `.github/workflows/proved.yml` for the pinned download.

```sh
bazel build //...
bazel test //...
tests/fetch.sh
evtx=bazel-bin/cli/evtx
tools=.cache/tools
tests/run.sh "$evtx" "$tools/evtx/samples"
python3 tests/readme.py "$evtx" "$tools/danderspritz-evtx/examples"
python3 tests/formats.py "$evtx" "$tools"/{evtx/samples,EVTX-ATTACK-SAMPLES,EVTX-to-MITRE-Attack,danderspritz-evtx/examples}
python3 tests/corpora.py "$evtx" "$tools/evtx_dump" "$tools"/{evtx/samples,EVTX-ATTACK-SAMPLES,EVTX-to-MITRE-Attack}
```

Run those commands in Bash. The fetch script downloads pinned public
samples and an independent executable. Neither is shipped. The sparse
offset test uses a Linux memfd and requires a file size limit above
4295036928 bytes. A warning means the large offsets went untested.

Run `python3 tests/faults.py .cache/tools/evtx/samples` in a separate
clean checkout. It temporarily edits sources and compiles one change
at a time. An interrupted build can leave edits or a faulty binary.
Build the original sources again before using the result.

## Where to add a test

- `damage.py` and `mutate_sample.py` try cuts and byte changes.
  `recovery.py`, `removed.py` and `fuzz.py` exercise damaged events.
- `values.py` and `projection.py` cover values, limits and flat fields.
  `formats.py` checks all views against the byte account.
- `triage.py` checks recovery marks, raw scans and the summary table.\n- `screen.py` covers folders, status and terminal controls.
  `lifetime.py` changes copies between reads. `io_errors.py` covers failed
  writes. `order.py` compares worker counts. `hostile.py` checks work limits.
- `windows.py` compares each value with what Windows showed for the same event.
- `compare.py` compares XML trees with evtx_dump, python-evtx and stored
  Windows output. `readers.py` also runs Hayabusa. Run these in an empty
  directory with absolute paths. See each script for arguments.
  `corpora.py` also reads [Nextron archives](https://github.com/NextronSystems/evtx-baseline/releases)
  one member at a time. Allow space for the largest member.

Update [the promises](docs/guarantees.md) and [reason table](docs/json.md#reasons)
with the code. State any weaker promise in the changelog. Keep proof
obligations enabled and free of holes and axioms. Cite the origin, revision
and license of code you port. Use GPL tools only as separate programs.

## Release

From a clean checkout run `tools/release.sh 0.2.1`. This builds with proofs
and writes the archive and checksum under `.scratch/release`. Supplying a
binary as the second argument skips the build. The script checks version
and format but cannot tell how the binary was built. CI tests the packaged
program. Only a matching version tag can produce an attestation and draft.
A maintainer reviews and publishes the draft.
