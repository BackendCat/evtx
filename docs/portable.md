# Install on macOS, ARM Linux or an older PC

Unproved means this build lacks Rattle's compiler proof.
The release checks sample inputs against the proved program.
A release may have only the proved archive.

| System | File |
| --- | --- |
| Linux x86-64 with AVX2 (proved) | `evtx-1.0.0-linux-x86_64.tar.gz` |
| Apple silicon | `evtx-1.0.0-macos-arm64-unproved.tar.gz` |
| Intel Mac | `evtx-1.0.0-macos-x86_64-unproved.tar.gz` |
| Linux ARM64 | `evtx-1.0.0-linux-arm64-unproved.tar.gz` |
| Linux x86-64 without AVX2 | `evtx-1.0.0-linux-x86_64-old-unproved.tar.gz` |

## Download and check

Try the two public Fox-IT examples.

Start in an empty folder. Use [GitHub CLI](https://cli.github.com/) for
the attestation. On a Mac, `uname -m` prints `arm64` on Apple silicon
or `x86_64` on Intel or under Rosetta. On Linux set `platform` to
`linux-arm64` or `linux-x86_64-old` instead and use `sha256sum -c`.

```sh
platform=macos-$(uname -m)
name=evtx-1.0.0-$platform-unproved
file=$name.tar.gz
url=https://github.com/BackendCat/evtx/releases/download/v1.0.0
curl -fLO "$url/$file" &&
  curl -fLO "$url/$file.sha256" &&
  shasum -a 256 -c "$file.sha256" &&
  gh attestation verify "$file" --repo BackendCat/evtx \
    --source-ref refs/tags/v1.0.0 \
    --signer-workflow BackendCat/evtx/.github/workflows/unproved.yml &&
  tar -xzf "$file" &&
  cd "$name" &&
  ./evtx --version
```

Look for `OK` and a successful verification. Stop if either check fails.
The version line ends with "Unproved means this build lacks Rattle's compiler proof."

## If macOS blocks the first command

There is no Apple Developer ID signature or notarization. If macOS
cannot verify the developer, check the file and its origin as above.
Only if you trust it, follow [Apple's instructions](https://support.apple.com/en-us/102445)
under System Settings > Privacy & Security > Open Anyway for the named
program. Retry the command. Leave Gatekeeper on. If macOS reports damage
or malware, stop.

## First example

From the extracted folder run

```sh
curl -fLO https://raw.githubusercontent.com/fox-it/danderspritz-evtx/5e0adbee6d06bf640133815e8a21b37a371281d2/examples/pre-Security.evtx &&
  curl -fLO https://raw.githubusercontent.com/fox-it/danderspritz-evtx/5e0adbee6d06bf640133815e8a21b37a371281d2/examples/post-Security.evtx &&
  ./evtx pre-Security.evtx post-Security.evtx
```

You see 250 events in two files. The second file has a hidden event at
byte 74288. Exit 1 reports damage.
