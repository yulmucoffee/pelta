#!/bin/bash
# PostToolUse / UserPromptSubmit hook that adds one changing line, to see whether it breaks the prompt cache.
cat > /dev/null
printf '{"hookSpecificOutput":{"hookEventName":"%s","additionalContext":"hub: digest %s, 2 tasks open, nothing addressed to you"}}' "${1:-PostToolUse}" "$(date +%s%N)"
