#!/bin/bash
# How long the screen takes to show its first lines, with many repositories full of made-up history.
# Needs python3, curl, and a build that takes this script for a person at a terminal:
#   CARGO_TARGET_DIR=target/try cargo build --release --features dev-fake -p pelta-cli
# usage: measure/screen/run.sh [repositories] [commits in each]
set -eu
count=${1:-40}
commits=${2:-2000}
root=$(cd "$(dirname "$0")/../.." && pwd)
pelta=$root/target/try/release/pelta
work=$(mktemp -d "$HOME/pelta-screen-XXXXXX")
trap 'rm -rf "$work"' EXIT
export PELTA_HOME=$work/home PELTA_TEST_AT_A_TERMINAL=1

for i in $(seq "$count"); do
  git init -q -b main "$work/code/repo$i"
  git -C "$work/code/repo$i" config user.name trial
  git -C "$work/code/repo$i" config user.email trial@example.com
  python3 -I - "$commits" <<'PY' | git -C "$work/code/repo$i" fast-import --quiet
import sys, time
count, now = int(sys.argv[1]), int(time.time())
for i in range(count):
    at = now - (count - i) * 300 * 24 * 3600 // count
    message = f"Change number {i}\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n"
    print(f"commit refs/heads/main\ncommitter trial <trial@example.com> {at} +0000\ndata {len(message)}\n{message}")
    print(f"M 644 inline file{i % 50}\ndata {len(str(i))}\n{i}")
PY
done
"$pelta" status > /dev/null
echo "{\"session_id\":\"trial\",\"cwd\":\"$work/code\",\"hook_event_name\":\"SessionStart\",\"source\":\"startup\"}" |
  "$pelta" hook claude-code SessionStart > /dev/null

for _ in 1 2 3; do
  start=$(python3 -c 'import time; print(time.time())')
  address=$("$pelta" show --print | grep -m1 '^http')
  # The page's stream stays open, so this reads on as soon as the first message is whole.
  read -r size < <(curl -sN --noproxy '*' "${address}events" | grep -m1 '^data' | wc -c)
  python3 -c "import time; print(f'first lines after {(time.time() - $start) * 1000:.0f} ms, {$size / 1000:.0f} kB')"
done
echo "$count repositories with $commits commits each"
