#!/usr/bin/env bash
# All tests of the program: run.sh EVTX SAMPLES
# SAMPLES is the folder samples/ of omerbenamram/evtx at v0.18.0 (tests/fetch.sh gets it).
set -euo pipefail
evtx=$(realpath "$1") samples=$(realpath "$2")
tests=$(realpath "$(dirname "$0")")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
check() {
  local script=$1
  shift
  echo "== $script"
  timeout 600 python3 "$tests/$script" "$evtx" "$@"
}
python3 "$tests/checks.py"
check damage.py --all
check values.py
check projection.py
check stable.py
check triage.py
check comparison.py
check hostile.py
check screen.py
check io_errors.py
check lifetime.py
check order.py "$samples"
check recovery.py "$samples"
check windows.py "$samples"
check streams.py "$samples"
check fuzz.py "$samples" 3000
check removed.py "$samples/Security_short_selected.evtx" 4 hidden.evtx
check edits.py "$samples/security.evtx"
check mutate_sample.py "$samples/Security_short_selected.evtx"
echo "all tests passed"
