#!/usr/bin/env bash
# All tests of the program: run.sh EVTX SAMPLES
# SAMPLES is the folder samples/ of omerbenamram/evtx at v0.18.0 (tests/fetch.sh gets it).
set -euo pipefail
evtx=$(realpath "$1") samples=$(realpath "$2")
tests=$(realpath "$(dirname "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
ulimit -f 400000
for test in "damage.py $evtx --all" "values.py $evtx" "projection.py $evtx" "hostile.py $evtx" "screen.py $evtx" \
  "io_errors.py $evtx" "order.py $evtx $samples" "recovery.py $evtx $samples" "streams.py $evtx $samples" \
  "removed.py $evtx $samples/Security_short_selected.evtx 4 hidden.evtx" \
  "mutate_sample.py $evtx $samples/Security_short_selected.evtx"; do
  echo "== ${test%% *}"
  # shellcheck disable=SC2086
  timeout 600 python3 "$tests"/$test
done
echo "all tests passed"
