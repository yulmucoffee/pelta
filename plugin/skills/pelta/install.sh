#!/bin/sh
# Installs pelta into ~/.local/bin and connects your agents: the latest one, or beside a release.txt
# the one that names, if its checksum is the one written there.
set -eu

# Everything is inside one function that is called on the last line, so a download that was cut
# short runs nothing.
main() {
  repo="yulmucoffee/pelta"
  dir="${PELTA_INSTALL_DIR:-$HOME/.local/bin}"

  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target="aarch64-apple-darwin" ;;
    Darwin-x86_64) target="x86_64-apple-darwin" ;;
    Linux-x86_64) target="x86_64-unknown-linux-musl" ;;
    Linux-aarch64 | Linux-arm64) target="aarch64-unknown-linux-musl" ;;
    # Git Bash, which Claude Code runs its commands in on Windows.
    MINGW*-x86_64 | MSYS*-x86_64) target="x86_64-pc-windows-msvc" ;;
    *) echo "pelta has no download for $(uname -s) $(uname -m) yet. Build it: cargo install --git https://github.com/$repo pelta-cli" >&2; exit 1 ;;
  esac

  case "$target" in
    *windows*) file="pelta-$target.zip" program="pelta.exe" ;;
    *) file="pelta-$target.tar.gz" program="pelta" ;;
  esac
  base="https://github.com/$repo/releases/latest/download"
  named=""
  # Only a script that was run from its own folder has one. A download that is piped in has not, and
  # the folder it runs in may be anyone's.
  case "$0" in
    */install.sh) [ -f "${0%/*}/release.txt" ] && named="${0%/*}/release.txt" ;;
  esac
  if [ -n "$named" ]; then base="https://github.com/$repo/releases/download/$(head -n 1 "$named")"; fi
  # For trying a build that is not released, as measure/install.sh does.
  if [ -n "${PELTA_RELEASE:-}" ]; then base="$PELTA_RELEASE" named=""; fi
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT

  curl -fsSL "$base/$file" -o "$work/$file"
  if [ -n "$named" ]; then
    cp "$named" "$work/checksums.txt"
  else
    curl -fsSL "$base/checksums.txt" -o "$work/checksums.txt"
  fi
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
  if [ -x "$dir/$program" ]; then had="$("$dir/$program" --version)"; else had=""; fi
  case "$file" in
    # Git Bash has no unzip everywhere, and its tar reads no zip. The tar of Windows does.
    *.zip) (cd "$work" && "$(cygpath -S)/tar.exe" -xf "$file" "$program") ;;
    *) tar -xzf "$work/$file" -C "$work" "$program" ;;
  esac
  chmod +x "$work/$program"
  # Put in place in one step, since an agent may be running it right now. Windows lets a program
  # that runs be renamed and not replaced, so there the old one steps aside first.
  cp "$work/$program" "$dir/.new-$$-$program"
  if [ -n "$had" ] && [ "$program" = pelta.exe ]; then
    rm -f "$dir"/.old-*-pelta.exe 2>/dev/null || true
    mv -f "$dir/$program" "$dir/.old-$$-$program"
  fi
  mv -f "$dir/.new-$$-$program" "$dir/$program"
  echo "installed $("$dir/pelta" --version) in $dir"

  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      profile="$HOME/.profile"
      case "${SHELL:-}" in
        */zsh) profile="$HOME/.zprofile" ;;
        */bash) [ -f "$HOME/.bash_profile" ] && profile="$HOME/.bash_profile" ;;
      esac
      if ! grep -qF "$dir" "$profile" 2>/dev/null; then
        printf '\nexport PATH="%s:$PATH"\n' "$dir" >> "$profile"
        echo "added $dir to your PATH in $profile. Open a new terminal for it to take effect."
      fi
      ;;
  esac

  if [ -n "$had" ]; then
    echo "it replaces $had. To connect an agent you installed since, run: pelta init"
    "$dir/pelta" init --connected
  else
    "$dir/pelta" init
  fi
}

main
