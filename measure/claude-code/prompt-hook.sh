#!/bin/bash
# UserPromptSubmit hook. A prompt that starts with "pelta " is answered here and never reaches the model.
here=$(cd "$(dirname "$0")" && pwd)
input=$(cat)
printf '%s\n' "$input" >> "$here/prompt-hook.log"
prompt=$(printf '%s' "$input" | python3 -I -c 'import sys, json; print(json.load(sys.stdin).get("prompt", ""))')
case "$prompt" in
  pelta\ *) printf '{"decision":"block","reason":"PELTA-INBOX-REASON-7731: item 12 from ben"}' ;;
esac
