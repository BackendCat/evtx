#!/bin/bash
# The fault tests read only the evtx samples. Fail on any other fetch.
set -euo pipefail
unset CDPATH
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/tests"
cp tests/fetch.sh "$work/tests/"
cat > "$work/git" <<'GIT'
#!/bin/bash
echo "$*" >> "$LOG"
[[ $* != *rev-parse* ]]
GIT
printf '#!/bin/bash\nexit 1\n' > "$work/curl"
chmod +x "$work"/{curl,git}
mkdir -p "$work/other/tests"
cd "$work"
CDPATH="$work/other" LOG="$work/log" PATH="$work:/usr/bin:/bin" bash tests/fetch.sh samples
[[ -d .cache/tools && ! -d other/.cache ]]
[[ $(grep -c ' fetch ' "$work/log") == 1 ]]
grep -q 'github.com/omerbenamram/evtx.git b6e1d6ca3eb14551c0675da9c0f9d0bbfcd47ef2$' "$work/log"
