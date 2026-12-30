#!/bin/sh
# Installs the latest pelta into ~/.local/bin and connects your agents. A line from a
# teammate's invite goes on with `sh -s -- join …`, and joins their team after that.
set -eu

# Everything is inside one function that is called on the last line, so a download that was cut
# short runs nothing.
main() {
  case "${1-join}" in
    join) ;;
    *) echo "after \`sh -s --\` this takes only \`join\`, from a teammate's invite. Nothing was installed." >&2; exit 1 ;;
  esac

  repo="yulmucoffee/pelta"
  dir="${PELTA_INSTALL_DIR:-$HOME/.local/bin}"

  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target="aarch64-apple-darwin" ;;
    Darwin-x86_64) target="x86_64-apple-darwin" ;;
    Linux-x86_64) target="x86_64-unknown-linux-musl" ;;
    *) echo "pelta has no download for $(uname -s) $(uname -m) yet. Build it: cargo install --git https://github.com/$repo pelta-cli" >&2; exit 1 ;;
  esac

  file="pelta-$target.tar.gz"
  base="https://github.com/$repo/releases/latest/download"
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT

  curl -fsSL "$base/$file" -o "$work/$file"
  curl -fsSL "$base/checksums.txt" -o "$work/checksums.txt"
  want="$(grep " $file\$" "$work/checksums.txt" | cut -d' ' -f1)"
  if command -v sha256sum >/dev/null 2>&1; then
    got="$(sha256sum "$work/$file" | cut -d' ' -f1)"
  else
    got="$(shasum -a 256 "$work/$file" | cut -d' ' -f1)"
  fi
  if [ -z "$want" ] || [ "$want" != "$got" ]; then
    echo "The download does not match its checksum. Nothing was installed." >&2
    exit 1
  fi

  mkdir -p "$dir"
  if [ -x "$dir/pelta" ]; then had="$("$dir/pelta" --version)"; else had=""; fi
  tar -xzf "$work/$file" -C "$dir" pelta
  chmod +x "$dir/pelta"
  echo "installed $("$dir/pelta" --version) in $dir"

  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      profile="$HOME/.profile"
      case "${SHELL:-}" in
        */zsh) profile="$HOME/.zprofile" ;;
        */bash) [ -f "$HOME/.bash_profile" ] && profile="$HOME/.bash_profile" ;;
      esac
      if ! grep -qsF "PATH=\"$dir:" "$profile"; then
        printf '\nexport PATH="%s:$PATH"\n' "$dir" >> "$profile"
        echo "added $dir to your PATH in $profile."
      fi
      echo "Open a new terminal to use pelta by its name."
      ;;
  esac

  if [ $# -gt 0 ]; then
    # Of what `init` says, only which agents it connected: what matters here is the join.
    "$dir/pelta" init | grep '^[A-Z]' || true
    "$dir/pelta" "$@"
  elif [ -n "$had" ]; then
    echo "it replaces $had. Your agents stay connected. To connect one you installed since, run: pelta init"
  else
    "$dir/pelta" init
  fi
}

main "$@"
