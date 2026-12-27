#!/bin/bash
# Gets what the tests read and compare with into `.cache/tools/`, each at a fixed version: public logs, and evtx_dump as its
# author released it. Nothing of it is in this repository or in a release.
set -euo pipefail

unset CDPATH
cd "$(dirname "$0")/.."
mkdir -p .cache/tools
cd .cache/tools

at() { # COMMIT FOLDER REPOSITORY
  if [ "$(git -C "$2" rev-parse HEAD 2> /dev/null)" != "$1" ]; then
    git init -q "$2"
    git -C "$2" fetch -q --depth 1 "https://github.com/$3.git" "$1"
    # A few files there that no test reads are only pointers to a large file store.
    git -C "$2" -c filter.lfs.smudge=cat -c filter.lfs.process= -c filter.lfs.required=false checkout -q FETCH_HEAD
  fi
}
at b6e1d6ca3eb14551c0675da9c0f9d0bbfcd47ef2 evtx omerbenamram/evtx
if [[ ${1:-} == samples ]]; then
  exit 0
fi

if ! echo "d780ee6ad322ad6b855b76a35c705bd2957893a9f846f7627c4ae0723c032610  evtx_dump" | sha256sum --check --status 2> /dev/null; then
  curl -sSfL -o evtx_dump \
    https://github.com/omerbenamram/evtx/releases/download/v0.18.0/evtx_dump-v0.18.0-x86_64-unknown-linux-musl
  echo "d780ee6ad322ad6b855b76a35c705bd2957893a9f846f7627c4ae0723c032610  evtx_dump" | sha256sum --check --quiet
  chmod +x evtx_dump
fi

at 5e0adbee6d06bf640133815e8a21b37a371281d2 danderspritz-evtx fox-it/danderspritz-evtx
at 4ceed2f4706daf601c212a8f91c113dd85349a2c EVTX-ATTACK-SAMPLES sbousseaden/EVTX-ATTACK-SAMPLES
at 474856008f037ccd42753f02a631b42690195829 EVTX-to-MITRE-Attack mdecrevoisier/EVTX-to-MITRE-Attack
