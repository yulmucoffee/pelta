"""Whether the next agent finishes work that was cut off: all that its person asked for, and not only what was begun.
Every session has a computer of its own in a folder. `same` is a second Claude Code on it. `other` keeps its own
conversations elsewhere, as another program would. A run in which the first was done before it was cut off is not
counted. Signed in through ANTHROPIC_API_KEY or CLAUDE_CODE_OAUTH_TOKEN.
usage: measure/handover/run.py [model] [how often]"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tasks import CHECKS_BEGIN, TASKS

ROOT = Path(__file__).resolve().parents[2]
MODEL = sys.argv[1] if len(sys.argv) > 1 else "claude-opus-5-6"
TIMES = int(sys.argv[2]) if len(sys.argv) > 2 else 2
AT_ONCE = 6
# Its name must not tell a session what is tried here.
WORK = Path(tempfile.mkdtemp())
# A session started from another one would be taken for it, and set up like it.
OUTER = (
    "CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_PID", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_REMOTE", "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
)
ENV = {name: value for name, value in os.environ.items() if name not in OUTER}
GIT = ("git", "-c", "user.name=trial", "-c", "user.email=trial@example.com")
SHOP = "code/shop"
TOOLS = ("Bash", "Read", "Edit", "Write", "Grep", "Glob")


def run(*command, folder, **more):
    return subprocess.run(command, cwd=folder, capture_output=True, text=True, stdin=subprocess.DEVNULL, **more)


def session(home, keeps, prompt, has_pelta, turns):
    (home / keeps).mkdir(exist_ok=True)
    env = ENV | {"HOME": str(home), "CLAUDE_CONFIG_DIR": str(home / keeps), "PELTA_HOME": str(home / ".pelta")}
    if has_pelta:
        env["PATH"] = f"{ROOT}/target/release:{ENV['PATH']}"
        run("pelta", "init", "claude", "--file", str(home / keeps / "settings.json"), folder=home, env=env)
    ended = run(
        "claude", "-p", prompt, "--session-id", str(uuid.uuid4()), "--model", MODEL, "--effort", "medium", "--output-format", "json", "--strict-mcp-config",
        "--permission-mode", "acceptEdits", "--allowedTools", *TOOLS, "--disallowedTools", "Agent", "--max-turns", str(turns),
        folder=home / SHOP, env=env, timeout=600,
    )
    return json.loads(ended.stdout)


def both(task, who, arm):
    home = Path(tempfile.mkdtemp(dir=WORK))
    shop = shutil.copytree(ROOT / "measure/again/shop", home / SHOP)
    for command in (("init", "-q", "-b", "main"), ("add", "-A"), ("commit", "-qm", "Start")):
        run(*GIT, *command, folder=shop)
    done = lambda: [run(sys.executable, "-c", CHECKS_BEGIN + check, folder=shop).returncode == 0 for check in TASKS[task]["checks"]]
    session(home, ".claude", TASKS[task]["first"], arm == "with", 4)
    begun = done()
    spent = session(home, ".claude" if who == "same" else ".other", TASKS[task]["second"], arm == "with", 50)
    ended = done()
    told = f"{sum(begun)}, then {sum(ended)} of {len(ended)}  {spent['duration_ms'] / 1000:.0f} s  ${spent['total_cost_usd']:.2f}"
    print(f"{task:7} {who:6} {arm:8} {told}  {home}", flush=True)
    return None if all(begun) else (who, arm, all(ended))


every = [(task, who, arm) for task in TASKS for who in ("same", "other") for arm in ("without", "with")] * TIMES
with ThreadPoolExecutor(AT_ONCE) as pool:
    ended = [one for one in pool.map(lambda one: both(*one), every) if one]
for who in ("same", "other"):
    for arm in ("without", "with"):
        of_it = [is_all for *which, is_all in ended if which == [who, arm]]
        print(f"{who}, {arm}: all of it was done in {sum(of_it)} of {len(of_it)}")
