#!/bin/sh
# Installs the build of this branch on a Mac, to try before it is released. Needs `gh`, signed in.
set -eu
main() {
  repo=yulmucoffee/pelta
  branch=claude/project-thread-ynpz2d
  again="then paste the same line again"
  command -v gh >/dev/null 2>&1 || { echo "GitHub's program gh is missing. Install it from https://cli.github.com (with Homebrew: brew install gh), $again." >&2; exit 1; }
  gh auth status >/dev/null 2>&1 || { echo "gh is not signed in to GitHub. Run: gh auth login   $again." >&2; exit 1; }
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    *) echo "this build is for a Mac" >&2; exit 1 ;;
  esac
  # Both people get the same build, whatever is worked on here meanwhile.
  head=dd30dd0d9cb2f0b9f0323c79447cbf208c19ea3e
  run=$(gh run list -R "$repo" -c "$head" -b "$branch" -w try -e push -s success -L 1 \
    --json databaseId -q '.[0].databaseId // empty')
  [ -n "$run" ] || { echo "the build to try is no longer there" >&2; exit 1; }
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  gh run download "$run" -R "$repo" -n pelta-for-mac -D "$work"
  dir="${PELTA_INSTALL_DIR:-$HOME/.local/bin}"
  mkdir -p "$dir"
  chmod +x "$work/$target/pelta"
  mv -f "$work/$target/pelta" "$dir/pelta"
  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      grep -qsF "PATH=\"$dir:" "$HOME/.zprofile" || printf '\nexport PATH="%s:$PATH"\n' "$dir" >> "$HOME/.zprofile"
      export PATH="$dir:$PATH"
      echo "$dir is in your PATH from the next terminal on" ;;
  esac
  echo "installed the build to try in $dir (commit $(echo "$head" | cut -c1-7))"
  "$dir/pelta" init
}
main
