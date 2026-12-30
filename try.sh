#!/bin/sh
# Installs the build of this branch on a Mac, to try before it is released. Needs `gh`, signed in.
# What follows `sh -s --` is run as a pelta command after that.
set -eu
main() {
  case "${1-join}" in join | invite) ;; *) echo "after \`sh -s --\` this takes only \`join\` or \`invite\`" >&2; exit 1 ;; esac
  repo=yulmucoffee/pelta
  again="then paste the same line again"
  command -v gh >/dev/null 2>&1 || { echo "GitHub's program gh is missing. Install it from https://cli.github.com (with Homebrew: brew install gh), $again." >&2; exit 1; }
  gh auth status >/dev/null 2>&1 || { echo "gh is not signed in to GitHub. Run: gh auth login   $again." >&2; exit 1; }
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    *) echo "this build is for a Mac" >&2; exit 1 ;;
  esac
  head=$(gh api "repos/$repo/commits/claude/try-the-team" -q .sha)
  run=$(gh run list -R "$repo" -b claude/try-the-team -w try -e push -s success -L 20 \
    --json databaseId,headSha -q "[.[] | select(.headSha == \"$head\")][0].databaseId // empty")
  [ -n "$run" ] || { echo "the build of $head is not finished yet; try again in a few minutes" >&2; exit 1; }
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  gh run download "$run" -R "$repo" -n pelta-for-mac -D "$work"
  dir="${PELTA_INSTALL_DIR:-$HOME/.local/bin}"
  mkdir -p "$dir"
  chmod +x "$work/$target/pelta"
  mv -f "$work/$target/pelta" "$dir/pelta"
  "$dir/pelta" --help | grep -q -- "--github" || { echo "the build in $dir is not the one to try" >&2; exit 1; }
  echo "installed the build to try in $dir (commit $(echo "$head" | cut -c1-7))"
  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      grep -qsF "PATH=\"$dir:" "$HOME/.zprofile" || printf '\nexport PATH="%s:$PATH"\n' "$dir" >> "$HOME/.zprofile"
      export PATH="$dir:$PATH"
      echo "$dir is in your PATH from the next terminal on" ;;
  esac
  "$dir/pelta" init
  if [ $# -gt 0 ]; then "$dir/pelta" "$@"; fi
}
main "$@"
