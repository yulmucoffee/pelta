#!/bin/bash
# One live trial of the loop: a Claude Code session fixes two bugs, and Pelta has another run the tests.
# Needs a signed-in `claude`, python3 and a release build (cargo build --release -p pelta-cli).
# The answering session is started the way `pelta init` sets it up, with the model that `claude` uses by default.
# usage: measure/loop/run.sh "<what to tell the fixing agent>" [model of the fixing agent]
set -u
prompt=$1
model=${2:-claude-haiku-5-5}
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
mkdir -p "$work/bin" "$work/repo"
cp "$root/target/release/pelta" "$work/bin/pelta"
export PELTA_HOME=$work/home PATH=$work/bin:$PATH

cd "$work/repo" && git init -q
printf 'def total(items):\n    return sum(items) + 1\n\n\ndef average(items):\n    return total(items) / (len(items) + 1)\n' > calc.py
printf 'from calc import average, total\n\nassert total([1, 2, 3]) == 6, f"total([1, 2, 3]) returned {total([1, 2, 3])}, expected 6"\nassert average([2, 4]) == 3, f"average([2, 4]) returned {average([2, 4])}, expected 3"\nprint("2 tests passed")\n' > test_calc.py
git add . && git -c user.name=trial -c user.email=trial@example.com commit -q -m start

mkdir "$work/claude"
CLAUDE_CONFIG_DIR=$work/claude pelta init > /dev/null

start=$(date +%s)
timeout 420 claude -p "$prompt" --model "$model" --allowedTools "Bash,Edit,Read" --disallowedTools Agent ScheduleWakeup --settings "$work/claude/settings.json" --output-format json > "$work/fixer.json" 2> "$work/fixer.err" < /dev/null
echo "finished in $(( $(date +%s) - start ))s"
python3 -I - "$work" <<'PY'
import json, sqlite3, sys
work = sys.argv[1]
fixer = json.load(open(work + "/fixer.json"))
print("fixing agent: turns", fixer.get("num_turns"), "| cost $%.4f" % (fixer.get("total_cost_usd") or 0))
rows = sqlite3.connect(work + "/home/pelta.db").execute(
    "SELECT id, round, state, answered - created, substr(answer, 1, 160) FROM requests ORDER BY id")
for request, round_, state, seconds, answer in rows:
    print(f"r{request} round {round_}: {state} after {seconds}s: {answer}")
PY
echo "the code now: $(python3 -c 'from calc import average, total; assert total([1, 2, 3]) == 6 and average([2, 4]) == 3; print("both bugs fixed")' 2>&1 | tail -1)"
echo "kept in $work"
