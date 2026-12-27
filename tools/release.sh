#!/bin/bash
# Usage: tools/release.sh VERSION [PROGRAM]
# With a program supplied, the caller is responsible for the proved build.
set -euo pipefail
unset CDPATH

cd "$(dirname "$0")/.."
version=$1
expected=$(sed -n 's/^    version = "\(.*\)",$/\1/p' MODULE.bazel)
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || $version != "$expected" ]]; then
  echo "Expected version $expected" >&2
  exit 1
fi
changes=$(git status --porcelain)
if [[ -n $changes ]]; then
  echo "Release from a clean checkout." >&2
  exit 1
fi
if [[ $# -lt 2 ]]; then
  bazel build //...
fi
program=${2:-bazel-bin/cli/evtx}
description=$(file -bL "$program")
if [[ $description != *ELF*64-bit*x86-64*static* ]]; then
  echo "Expected a static Linux x86-64 binary." >&2
  exit 1
fi
name=evtx-$version-linux-x86_64
stage=.scratch/package
out=.scratch/release
mkdir -p "$stage" "$out"
install -m 755 "$program" "$stage/evtx"
actual=$("$stage/evtx" --version)
if [[ $actual != "evtx $version" ]]; then
  echo "The program has a different version." >&2
  exit 1
fi
tools/licenses.sh > "$stage/LICENSES-OF-OTHERS.txt"
chmod 644 "$stage/LICENSES-OF-OTHERS.txt"

# Use committed sources for the links in the manuals. No caches or sample logs.
git -c tar.umask=0022 archive --format=tar --prefix="$name/" \
  --add-file="$stage/evtx" --add-file="$stage/LICENSES-OF-OTHERS.txt" HEAD -- \
  LICENSE THIRD_PARTY.md README.md CHANGELOG.md SECURITY.md CONTRIBUTING.md \
  docs binxml cli document proofs quoting specs src | gzip -n9 > "$stage/$name.tar.gz"
(cd "$stage" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
mv -f "$stage/$name.tar.gz" "$stage/$name.tar.gz.sha256" "$out/"
(cd "$out" && sha256sum -c "$name.tar.gz.sha256")
