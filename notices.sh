#!/bin/sh
# Prints the licence notice of every crate and file built into pelta, for the release archives.
set -eu

cd "$(dirname "$0")"
logos="$PWD/crates/pelta/src/screen/logos/LICENSE"
tree() { cargo tree --locked -p pelta-cli -e normal --prefix none ${target:+--target "$target"} "$@"; }
target="${1:-}"
# A macro runs while building and is not in pelta, and neither is anything only a macro uses.
macros="$(tree | grep '(proc-macro)' | cut -d' ' -f1 | sort -u | sed 's/^/--prune /')"
crates="$(tree $macros | grep -v '^pelta-cli ' | cut -d' ' -f1,2 | sort -u)"
cd "${CARGO_HOME:-$HOME/.cargo}/registry/src"

echo "pelta is built with the crates and files below. Each is used under the licence that follows its name."
echo "$crates" | while read -r name version; do
  version="${version#v}"
  set -- */"$name-$version"
  notice=""
  for candidate in LICENSE-MIT LICENSE LICENSE.md LICENSE.txt; do
    if [ -f "$1/$candidate" ]; then
      notice="$1/$candidate"
      break
    fi
  done
  if [ -z "$notice" ]; then
    echo "error: $name $version has no licence notice this script knows how to find" >&2
    echo "next: cargo fetch --locked, then add the name of its licence file to notices.sh" >&2
    exit 1
  fi
  printf '\n---- %s %s ----\n\n' "$name" "$version"
  cat "$notice"
done

printf '\n---- agent logos, from @lobehub/icons-static-svg ----\n\n'
cat "$logos"
