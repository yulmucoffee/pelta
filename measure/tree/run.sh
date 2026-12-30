#!/bin/bash
# One live look at the tree: a Claude Code session hands a command to a subagent, the subagent
# starts another Claude Code from its shell, and the session then starts one that fails at once.
# Needs a signed-in `claude` and a release build (cargo build --release -p pelta-cli).
# usage: measure/tree/run.sh [model]
set -u
model=${1:-claude-haiku-5-5}
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
mkdir -p "$work/bin" "$work/repo" "$work/claude"
cp "$root/target/release/pelta" "$work/bin/pelta"
export PELTA_HOME=$work/home PATH=$work/bin:$PATH

cd "$work/repo" && git init -q
CLAUDE_CONFIG_DIR=$work/claude pelta init > /dev/null
hooks=$work/claude/settings.json

timeout 300 claude -p "Do exactly three things, in order. First: use the Agent tool (subagent_type general-purpose) with this prompt: Run this shell command with the Bash tool and then reply done: claude -p 'reply with the single word ok' --model $model --settings $hooks --disallowedTools ScheduleWakeup Agent . Second: wait for that agent to finish, then run this shell command yourself with the Bash tool, once: claude -p --no-such-option . It fails, and that is expected. Third: reply finished." \
  --model "$model" --settings "$hooks" --allowedTools Bash Agent --disallowedTools ScheduleWakeup > "$work/session.out" 2>&1 < /dev/null

pelta tree
for run in $(pelta tree | sed -n 's/^ *\(t[0-9]*\) .*/\1/p'); do
  record=$(pelta tree "$run" | sed -n 's/^record: \(\/.*\)/\1/p')
  [ -n "$record" ] && { [ -s "$record" ] && echo "$run: its record is there" || echo "$run: no file at $record"; }
done
echo "kept in $work"
