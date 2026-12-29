#!/bin/bash
# PreToolUse hook for Bash. An approve command asks the person, whatever the permission mode.
here=$(cd "$(dirname "$0")" && pwd)
input=$(cat)
printf '%s\n' "$input" >> "$here/approve-hook.log"
command=$(printf '%s' "$input" | python3 -I -c 'import sys, json; print(json.load(sys.stdin).get("tool_input", {}).get("command", ""))')
case "$command" in
  *pelta\ ok*) printf '{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"ask","permissionDecisionReason":"Pelta: approve request 12 from ben?"}}' ;;
esac
