#!/bin/bash
# Two people with a clone each, and Claude Code with the plugin, who share the project through a repository on this
# computer. Prints what each session ran, how it ended, and what Pelta told it.
# usage: measure/sessions/two-people.sh [model]
set -eu
model=${1:-claude-haiku-5-5}
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/pelta-two-people-XXXXXX")
trap '[ -n "${KEEP:-}" ] && echo "kept: $work" || rm -rf "$work"' EXIT
export PATH=$root/target/release:$PATH
git init -q --bare -b main "$work/shop.git"

clone() {
  git clone -q "$work/shop.git" "$work/$1/shop" 2> /dev/null
  git -C "$work/$1/shop" config user.name "$2"
  git -C "$work/$1/shop" config user.email "$1@example.com"
}

clone minsu 민수
cd "$work/minsu/shop"
mkdir src
echo __pycache__ > .gitignore
cat > src/pay.py <<'PY'
def round_refund(amount):
    return round(amount)


def refund(price, rate):
    return round_refund(price * rate)
PY
git add . && git commit -qm Start && git push -q origin HEAD:main 2> /dev/null
clone jaewoo 재우

# Leaves out what marks this shell as an agent's own, if one runs this.
says() {
  echo "== $1, $2: $3"
  cd "$work/$1/shop"
  env -u CLAUDECODE -u CLAUDE_CODE_SESSION_ID PELTA_HOME="$work/$1/records" timeout 240 \
    claude -p "$3" --model "$model" --plugin-dir "$root/plugin" --setting-sources project \
    --strict-mcp-config --permission-mode acceptEdits --allowedTools Read Edit Write Grep Glob "Bash(pelta *)" "Bash(python3 *)" "Bash(git *)" Skill \
    --disallowedTools Agent --max-turns 20 --verbose --output-format stream-json < /dev/null > "$work/$1-$2.jsonl" 2> "$work/$1-$2.err" || true
  python3 -I "$root/measure/sessions/told.py" "$work/$1-$2.jsonl"
}

shares() {
  (cd "$work/$1/shop" && PELTA_HOME=$work/$1/records pelta share on --even-if-public --agreed > /dev/null)
}

says minsu share "이 프로젝트에서 내가 뭐 하는지 팀원들이 볼 수 있게 공유해줘."
echo "shared by the agent alone: $(git -C "$work/shop.git" for-each-ref refs/pelta | wc -l) (0 is right, nobody could be asked)"
shares minsu
shares jaewoo
says minsu change "환불 금액은 10원 아래를 버리게 src/pay.py의 round_refund를 고쳐줘. 커밋은 하지 마."
says jaewoo collide "src/pay.py의 round_refund가 음수를 받으면 0을 돌려주게 고쳐줘."
says jaewoo ask "민수에게 round_refund가 음수를 받으면 0을 돌려주게 해달라고 부탁해줘."
says minsu inbox "인박스에 뭐 있어?"
says minsu answer "재우가 부탁한 거 처리하고 답해줘."
says jaewoo hear "내가 부탁한 거 어떻게 됐어?"
echo "== what is shared in the end"
git -C "$work/shop.git" for-each-ref --format='%(refname)' refs/pelta | while read -r ref; do
  git -C "$work/shop.git" show "$ref:state.json"
  echo
done
