#!/bin/sh
# Installs the program that was just built, as a release would be, into an empty home with Claude
# Code in it, and runs the hook that was written there as the agent would.
# usage: cargo build --release -p pelta-cli && sh measure/install.sh
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/release" "$work/home/.claude"
cd "$root/target/release"
case "$(uname -s)" in
  MINGW* | MSYS*)
    7z a -bso0 "$work/release/pelta-x86_64-pc-windows-msvc.zip" pelta.exe
    from="file:///$(cygpath -m "$work/release")"
    ;;
  *)
    for target in aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-musl aarch64-unknown-linux-musl; do
      tar -czf "$work/release/pelta-$target.tar.gz" pelta
    done
    from="file://$work/release"
    ;;
esac
cd "$work/release"
# Git Bash marks a file read as it is with a star before its name, and a release has none.
if command -v sha256sum > /dev/null 2>&1; then sha256sum pelta-*; else shasum -a 256 pelta-*; fi | sed 's/ \*/  /' > checksums.txt

export HOME="$work/home"
unset PELTA_HOME USERPROFILE CLAUDE_CODE_REMOTE
cd "$work"
PELTA_RELEASE="$from" sh "$root/plugin/skills/pelta/install.sh"
# A second time, over the one that is there.
PELTA_RELEASE="$from" sh "$root/plugin/skills/pelta/install.sh"

git init -q "$work/shop"
"$HOME/.local/bin/pelta" doctor | grep -q "not heard from yet"
for at in SessionStart UserPromptSubmit; do
  hook=$(jq -r ".hooks.$at[-1].hooks[0].command" "$HOME/.claude/settings.json")
  printf '{"session_id":"s1","cwd":"%s","hook_event_name":"%s","prompt":"Carry on"}' "$work/shop" "$at" | sh -c "$hook"
done
# The hooks that no agent waits for write a moment later.
sleep 2
"$HOME/.local/bin/pelta" doctor
"$HOME/.local/bin/pelta" doctor | grep -q "Claude Code: connected, heard from just now"

# A session in the cloud begins on an empty computer with nothing but the plugin.
export HOME="$work/cloud"
mkdir -p "$HOME/.claude"
hook=$(jq -r ".hooks.SessionStart[0].hooks[0].command" "$root/plugin/hooks/claude-code.json")
printf '{"session_id":"s2","cwd":"%s","hook_event_name":"SessionStart"}' "$work/shop" |
  CLAUDE_CODE_REMOTE=true CLAUDE_PLUGIN_ROOT="$root/plugin" PELTA_RELEASE="$from" PATH="/usr/bin:/bin:$PATH" sh -c "$hook"
"$HOME/.local/bin/pelta" --version
# The plugin has the hooks, and a second set would hold them back.
test ! -e "$HOME/.claude/settings.json"
