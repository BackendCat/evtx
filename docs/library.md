# Call the library from another project

Pass just the file header to `header`. Each result gives a start, an exclusive end and a code.
Seven bytes are too few for a 4096-byte header. Empty input gives no spans.
For a nonempty slice the [contract](../src/lib.rt) requires one span covering it.
The [definitions](../specs/Lib.antt) require `SHORT_FILE` to mean a length other than 4096.
A caller can pass the wrong slice. The proof cannot tell which file it came from or whether records were removed.
See [the limits of the checks](guarantees.md).

## Build the example

Use a fresh folder on x86-64 Linux. Copy `.bazelrc` and `.bazelversion` from this release.
Install the [pinned Rattle compiler](../CONTRIBUTING.md) under `.cache/upstream`.
Create these three files.

`MODULE.bazel`

```python
module(name = "try_evtx")
bazel_dep(name = "rattle")
bazel_dep(name = "evtx")
git_override(
    module_name = "evtx",
    remote = "https://github.com/BackendCat/evtx.git",
    tag = "v1.0.0",
)
local_path_override(
    module_name = "rattle",
    path = ".cache/upstream/rattle",
)
```

`BUILD.bazel`

```python
load("@rattle//bazel:rules.bzl", "rattle_binary")

rattle_binary(
    name = "read",
    deps = ["@evtx//:framing", "@rattle//library/std"],
)
```

`src/main.rs`

```rust
fn main() {
    for (start, end, kind) in framing::header(b"ElfFile") {
        println!("{start}..{end} short={}", kind == framing::SHORT_FILE);
    }
}
```

Run from the project folder.

```sh
bazel build //:read && ./bazel-bin/read
```

Expected output

```text
0..7 short=true
```
