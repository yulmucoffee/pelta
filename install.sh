#!/bin/sh
# Installs the latest pelta into ~/.local/bin and connects your agents. With a version, only the
# program of that release: whoever asks for one, such as a plugin, connects the agent itself.
set -eu

# Everything is inside one function that is called on the last line, so a download that was cut
# short runs nothing.
main() {
  repo="yulmucoffee/pelta"
  dir="${PELTA_INSTALL_DIR:-$HOME/.local/bin}"
  version="${1:-}"

  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target="aarch64-apple-darwin" ;;
    Darwin-x86_64) target="x86_64-apple-darwin" ;;
    Linux-x86_64) target="x86_64-unknown-linux-musl" ;;
    *) echo "pelta has no download for $(uname -s) $(uname -m) yet. Build it: cargo install --git https://github.com/$repo pelta-cli" >&2; exit 1 ;;
  esac

  file="pelta-$target.tar.gz"
  base="https://github.com/$repo/releases/latest/download"
  [ -z "$version" ] || base="https://github.com/$repo/releases/download/v$version"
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
  # Put in place in one step, since an agent may be running it right now.
  tar -xzf "$work/$file" -C "$work" pelta
  chmod +x "$work/pelta"
  cp "$work/pelta" "$dir/.pelta.$$"
  mv -f "$dir/.pelta.$$" "$dir/pelta"
  echo "installed $("$dir/pelta" --version) in $dir"

  if [ -n "$version" ]; then
    [ -z "$had" ] || "$dir/pelta" init --connected
    return
  fi

  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      profile="$HOME/.profile"
      case "${SHELL:-}" in
        */zsh) profile="$HOME/.zprofile" ;;
        */bash) [ -f "$HOME/.bash_profile" ] && profile="$HOME/.bash_profile" ;;
      esac
      printf '\nexport PATH="%s:$PATH"\n' "$dir" >> "$profile"
      echo "added $dir to your PATH in $profile. Open a new terminal for it to take effect."
      ;;
  esac

  if [ -n "$had" ]; then
    echo "it replaces $had. To connect an agent you installed since, run: pelta init"
    "$dir/pelta" init --connected
  else
    "$dir/pelta" init
  fi
}

main "$@"
