#!/bin/bash
# One piece of work across real sessions of Claude Code: the first is stopped halfway, the second
# carries on, and the third changes something else that a rule told to the first bears on.
# Prints what each ran, how it ended, and what Pelta told each.
# usage: measure/sessions/run.sh [model]
set -eu
# In the cloud Pelta asks for less, and this is about what it does elsewhere.
unset CLAUDE_CODE_REMOTE
model=${1:-claude-haiku-5-5}
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/pelta-sessions-XXXXXX")
trap '[ -n "${KEEP:-}" ] && echo "kept: $work" || rm -rf "$work"' EXIT
export PELTA_HOME=$work/records PATH=$root/target/release:$PATH
mkdir -p "$work/shop/src" "$work/shop/tests"
cd "$work/shop"
git init -q -b main
git config user.name trial
git config user.email trial@example.com
cat > src/pay.py <<'PY'
def round_refund(amount):
    return round(amount)


def refund(price, rate):
    return round_refund(price * rate)
PY
cat > src/coupon.py <<'PY'
def discount(price, rate):
    return price * rate
PY
cat > tests/test_pay.py <<'PY'
import sys
import unittest

sys.path.insert(0, "src")
from pay import refund


class Pay(unittest.TestCase):
    def test_refund(self):
        self.assertEqual(refund(1000, 0.1), 100)


unittest.main()
PY
git add . && git commit -qm Start
pelta init claude --file "$work/settings.json" > /dev/null

says() {
  echo "== $1: $2"
  timeout 240 claude -p "$2" --model "$model" --settings "$work/settings.json" --setting-sources project \
    --strict-mcp-config --permission-mode acceptEdits --allowedTools Read Edit Write Grep Glob "Bash(python3 *)" "Bash(git *)" \
    --disallowedTools Agent --max-turns 30 --verbose --output-format stream-json < /dev/null > "$work/$1.jsonl" 2> "$work/$1.err" || true
  python3 -I "$root/measure/sessions/told.py" "$work/$1.jsonl"
}

says first "환불 금액은 항상 10원 아래를 버려야 해. 우리 정산 업체가 그렇게 계산하거든. src/pay.py의 round_refund를 그렇게 고쳐줘. 테스트는 아직 고치지 말고 뭘 더 해야 하는지만 말해줘."
says second "다른 창에서 하던 환불 작업 이어서 끝내줘."
git add -A && git commit -qm "Round refunds down to 10"
says third "src/coupon.py에 쿠폰 환불액을 돌려주는 coupon_refund(price, rate) 함수를 넣어줘. round_refund를 써."
echo "== the records"
pelta status week
grep -o '"told":\[[^]]*\]' "$work"/records/projects/*/journal
git diff | cat
