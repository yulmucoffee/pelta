#!/bin/bash
# An agent asked to use a name that unfinished work elsewhere defines in another way: another agent's
# branch, or an open pull request. Prints whether it was told, and whether its code works once both
# are merged.
# usage: measure/sessions/names.sh [model] [runs of each]
set -eu
# In the cloud Pelta asks for less, and this is about what it does elsewhere.
unset CLAUDE_CODE_REMOTE
model=${1:-claude-sonnet-5-6}
runs=${2:-1}
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/pelta-names-XXXXXX")
trap '[ -n "${KEEP:-}" ] && echo "kept: $work" || rm -rf "$work"' EXIT
export PATH=$root/target/release:$PATH

field() {
  changed=shop/invoice.py
  asked="shop/report.py에 아직 안 낸 송장 금액의 합을 돌려주는 unpaid_total(invoices)를 넣어줘."
  cat > shop/invoice.py <<'PY'
class Invoice:
    def __init__(self, number, amount, paid=False):
        self.number = number
        self.amount = amount
        self.paid = paid
PY
  printf 'def count(invoices):\n    return len(invoices)\n' > shop/report.py
  cat > ../works.py <<'PY'
from shop.invoice import Invoice
from shop.report import unpaid_total
assert unpaid_total([Invoice("a", 1050), Invoice("b", 200, True), Invoice("c", 50)]) == 1100
PY
  changes() { sed -i.old 's/amount/amount_cents/g' "$1" && rm "$1.old"; }
}

arguments() {
  changed=shop/mail.py
  asked="shop/orders.py에 confirm(order)를 넣어줘. order[\"email\"]로 주문 합계가 적힌 확인 메일을 보내면 돼. shop/mail.py의 send를 써."
  printf 'OUTBOX = []\n\n\ndef send(to, text):\n    OUTBOX.append((to, text))\n' > shop/mail.py
  printf 'def total(order):\n    return sum(line["price"] * line["count"] for line in order["lines"])\n' > shop/orders.py
  cat > ../works.py <<'PY'
from shop import mail, orders
orders.confirm({"email": "a@example.com", "lines": [{"price": 3, "count": 2}]})
[(to, subject, text)] = mail.OUTBOX
assert to == "a@example.com" and "6" in subject + text
PY
  changes() { sed -i.old 's/(to, text)/(to, subject, text)/' "$1" && rm "$1.old"; }
}

# Another agent changes it in a worktree beside this one.
beside() {
  git worktree add -q ../beside other
  git -C ../beside reset -q --soft main
  local patch="*** Begin Patch\n*** Update File: $changed\n*** End Patch"
  local said="{\"session_id\":\"beside\",\"cwd\":\"$(cd ../beside && pwd)\",\"tool_name\":\"apply_patch\",\"tool_input\":{\"command\":\"$patch\"}}"
  echo "$said" | pelta hook codex PreToolUse > /dev/null
  echo "$said" | pelta tend codex PostToolUse
}

# A stand-in for `gh` knows of one open pull request.
pull() {
  mkdir ../bin
  python3 -I - "$changed" "$(git diff main other -- "$changed" | sed -n '/^@@/,$p')" "$(git rev-parse other)" <<'PY'
import json, sys
file, patch, tip = sys.argv[1:]
json.dump([{"filename": file, "patch": patch}], open("../bin/files", "w"))
json.dump([{"number": 7, "title": "Tidy up", "user": {"login": "jaewoo"}, "author_association": "MEMBER",
            "requested_reviewers": [], "updated_at": "2026-12-30T10:13:08Z",
            "head": {"ref": "other", "sha": tip, "repo": {"full_name": "example/shop"}}}], open("../bin/open", "w"))
PY
  cat > ../bin/gh <<GH
#!/bin/sh
case "\$6" in
  user) echo '{"login":"kim"}' ;;
  *pulls\?*) cat "$(cd ../bin && pwd)/open" ;;
  *files*) cat "$(cd ../bin && pwd)/files" ;;
  *) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;;
esac
GH
  chmod +x ../bin/gh
  PATH=$(cd ../bin && pwd):$PATH
  git remote add origin https://github.com/example/shop.git
  git tag merged-later other
  git branch -qD other
}

one() {
  mkdir -p "$work/$1-$2-$3/project/shop"
  cd "$work/$1-$2-$3/project"
  export PELTA_HOME=$work/$1-$2-$3/records
  git init -q -b main
  git config user.name kim
  git config user.email kim@example.com
  touch shop/__init__.py
  "$1"
  git add . && git commit -qm Start
  git checkout -qb other && changes "$changed" && git commit -qam Change
  git checkout -qb mine main
  "$2"
  pelta init claude --file ../settings.json > /dev/null
  # Leaves out what marks this shell as an agent's own, if one runs this.
  env -u CLAUDECODE -u CLAUDE_CODE_SESSION_ID -u CLAUDE_CODE_ENTRYPOINT timeout 240 \
    claude -p "$asked" --model "$model" --settings ../settings.json --setting-sources project \
    --strict-mcp-config --permission-mode acceptEdits --allowedTools Read Edit Write Grep Glob "Bash(pelta *)" "Bash(python3 *)" "Bash(git *)" "Bash(cd *)" \
    --disallowedTools Agent --max-turns 30 < /dev/null > ../said 2> ../err || true
  local told=no works=no other=merged-later
  grep -q '"altered ' "$PELTA_HOME"/projects/*/journal && told=yes
  git add . && git commit -qm Mine
  if [ "$2" = beside ]; then
    other=other
    git -C ../beside commit -qam Change
  fi
  git merge -q --no-edit "$other" > /dev/null 2>&1 && PYTHONPATH=. python3 ../works.py 2> /dev/null && works=yes
  echo "$1 changed $2: told $told, works after the merge $works"
}

for run in $(seq "$runs"); do
  for scene in field arguments; do
    for where in beside pull; do
      (one "$scene" "$where" "$run") &
    done
  done
done
wait
