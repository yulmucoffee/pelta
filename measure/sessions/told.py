"""Prints what one Claude Code session ran, and how it ended."""
import json
import sys

for line in open(sys.argv[1], encoding="utf-8"):
    try:
        event = json.loads(line)
    except ValueError:
        continue
    message = event.get("message")
    for part in (message.get("content") if isinstance(message, dict) else None) or []:
        if isinstance(part, dict) and part.get("type") == "tool_result" and part.get("is_error"):
            print("  refused or failed:", str(part.get("content"))[:300])
        if isinstance(part, dict) and part.get("type") == "tool_use":
            given = part["input"]
            print("  ran:", part["name"], (given.get("command") or given.get("file_path") or "")[:300])
    if event.get("type") == "result":
        print("  end:", event.get("result"), f"({event.get('num_turns')} turns, {event.get('duration_ms', 0) // 1000} s)")
