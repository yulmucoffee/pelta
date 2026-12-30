#!/bin/sh
# Installs the build of this branch on a Mac, to try before it is released. Needs `gh`, signed in.
set -eu
main() {
  repo=yulmucoffee/pelta
  command -v gh >/dev/null 2>&1 || { echo "gh is not installed. Run: brew install gh && gh auth login" >&2; exit 1; }
  gh auth status >/dev/null 2>&1 || { echo "gh is not signed in. Run: gh auth login" >&2; exit 1; }
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    *) echo "this build is for a Mac" >&2; exit 1 ;;
  esac
  run=$(gh run list -R "$repo" -b claude/try-the-team -w try -s success -L 1 --json databaseId -q '.[0].databaseId')
  [ -n "$run" ] || { echo "there is no finished build to try yet" >&2; exit 1; }
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  gh run download "$run" -R "$repo" -n pelta-for-mac -D "$work"
  dir="${PELTA_INSTALL_DIR:-$HOME/.local/bin}"
  mkdir -p "$dir"
  chmod +x "$work/$target/pelta"
  mv -f "$work/$target/pelta" "$dir/pelta"
  "$dir/pelta" --help | grep -q -- "--github" || { echo "the build in $dir is not the one to try" >&2; exit 1; }
  echo "installed the build to try in $dir (run $run)"
  case ":$PATH:" in *":$dir:"*) ;; *) echo "add it to this terminal: export PATH=\"$dir:\$PATH\"" ;; esac
  "$dir/pelta" init
}
main
