#!/bin/sh
# What the agent programs on this computer offer a connection: which are here, their versions, the
# lines of their help about answering with nobody watching, sandboxes, hooks and sign-in, and
# whether each says its owner is signed in. It starts no agent and spends nothing. It prints no
# account: a sign-in check gives only how it ended, and the home folder is written as ~.
# usage: measure/agents/run.sh
set -u

limited() {
  "$@" </dev/null 2>&1 &
  running=$!
  ( sleep 15; kill "$running" 2>/dev/null ) >/dev/null 2>&1 &
  watching=$!
  wait "$running" 2>/dev/null
  ended=$?
  kill "$watching" 2>/dev/null
  return "$ended"
}
plain() { sed -e "s|$HOME|~|g" -e 's/[[:cntrl:]]\[[0-9;]*m//g'; }
is_there() { [ -e "$1" ] && echo yes || echo no; }

about='sandbox|hook|prompt|print|headless|non-interactive|exec|one-?shot|approv|permission|yolo|trust|output|format|resume|session|login|logout|auth|status|doctor|mcp|model|config|profile|rules|agents\.md'

help_of() {
  echo "  \$ $*"
  limited "$@" | plain | grep -iE "$1|$about" | cut -c1-160 | head -"$lines" | sed 's/^/    /'
}

signed_in() {
  limited "$@" >/dev/null
  echo "  \$ $* ends with: $?"
}

look() {
  program=$1
  shift
  echo
  echo "== $program"
  place=$(command -v "$program" 2>/dev/null) || { echo "  not installed"; return 1; }
  echo "  at: $(echo "$place" | plain)"
  echo "  version: $(limited "$program" --version | plain | head -1)"
}

lines=40
look claude && signed_in claude auth status

look codex && {
  signed_in codex login status
  help_of codex exec --help
}

look grok && {
  topics=$about
  about=. lines=120
  help_of grok --help
  about=$topics lines=40
  for part in hooks sandbox exec run auth login; do
    limited grok --help | grep -qiE "^ +$part( |$)" && help_of grok "$part" --help
  done
}

lines=60
look agy && {
  signed_in agy login --status
  help_of agy --help
}

look hermes && {
  signed_in hermes auth status
  help_of hermes --help
  help_of hermes hooks --help
}

echo
echo "== where they keep their settings (is it there)"
for kept in .claude/settings.json .codex/hooks.json .codex/config.toml \
  .grok .grok/config.toml .grok/hooks .grok/hooks-paths .grok/sandbox.toml \
  .gemini/antigravity-cli/settings.json .gemini/config/hooks.json .agents \
  .hermes/config.yaml .hermes/plugins; do
  echo "  ~/$kept: $(is_there "$HOME/$kept")"
done

echo
echo "== places to run them"
for place in herdr orca; do
  echo "  $place on the path: $(command -v "$place" >/dev/null 2>&1 && echo yes || echo no)"
done
for app in Herdr Orca Antigravity; do
  echo "  /Applications/$app.app: $(is_there "/Applications/$app.app")"
done
echo "  this terminal calls itself: ${TERM_PROGRAM-nothing}"
echo "  names in this terminal's environment that an agent or a place set:"
env | cut -d= -f1 | grep -iE 'claude|codex|grok|xai|agy|antigravity|gemini|hermes|herdr|orca|pelta' | sort | sed 's/^/    /'
