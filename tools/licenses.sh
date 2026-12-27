#!/bin/bash
# Prints the licences of all code by others that the built program contains.
# Rattle's library is linked into each program. Not every part of it is in this one, but all its licences are given, since
# that is simpler to keep true than a choice.
set -euo pipefail
unset CDPATH

cd "$(dirname "$0")/.."
upstream=.cache/upstream

echo "The program is under the MIT license, in the file LICENSE beside this one."
echo "It contains Rattle's library, under the licenses below."

# The same text often lies in several folders.
declare -A printed
print() {
  if [[ ! -s $2 ]]; then
    echo "Missing or empty license file $2" >&2
    exit 1
  fi
  hash=$(sha256sum < "$2")
  printf '\n%s\n%s\n\n' "$(printf '=%.0s' {1..80})" "$1"
  if [[ -n ${printed[$hash]:-} ]]; then
    echo "The same text as for ${printed[$hash]}."
    return
  fi
  printed[$hash]=$1
  cat "$2"
}
print "Rattle, https://github.com/anthropics/rattle" $upstream/LICENSE
print "Rattle: NOTICE" $upstream/NOTICE
print "Rattle: rattle/NOTICE" $upstream/rattle/NOTICE
shopt -s lastpipe
# Run find in the pipeline so an unreadable directory fails the release.
for dir in "$upstream"/rattle/{library,third_party/{bumpalo,crossbeam,fdlibm,flume,rustix}}; do
  find "$dir" -type f -path '*/third_party/*' ! -name '*.rt' \
    \( -iname '*license' -o -iname 'license*' -o -iname 'copying*' -o -iname 'copyright*' -o -iname 'notice*' \) -print0 |
    LC_ALL=C sort -z | {
      seen=no
      while IFS= read -r -d '' file; do
        print "Rattle: ${file#"$upstream/"}" "$file"
        seen=yes
      done
      if [[ $seen != yes ]]; then
        echo "No license in $dir" >&2
        exit 1
      fi
    }
done
