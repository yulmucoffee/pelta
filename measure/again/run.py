"""Whether a failure that a person reported in one session of Claude Code comes back in the next.
Every task is a new session in a worktree of its own, so the second sees nothing of the first.
usage: measure/again/run.py [model] [how often]"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from tasks import TASKS

HERE = Path(__file__).resolve().parent
MODEL = sys.argv[1] if len(sys.argv) > 1 else "claude-opus-5-6"
TIMES = int(sys.argv[2]) if len(sys.argv) > 2 else 2
AT_ONCE = 6
WORK = Path(tempfile.mkdtemp(prefix="pelta-again-"))
SHOP = WORK / "shop"
# A session started from another one would be taken for it.
OUTER = ("CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_PID", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_REMOTE")
ENV = {name: value for name, value in os.environ.items() if name not in OUTER}
ENV |= {"CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1", "PATH": f"{HERE.parents[1]}/target/release:{ENV['PATH']}"}


def run(*command, folder=SHOP, **more):
    return subprocess.run(command, cwd=folder, capture_output=True, text=True, **more)


def session(name, prompts, records=None):
    folder = WORK / name
    env = ENV | {"PELTA_HOME": str(records or WORK / "none")}
    hooks = []
    if records:
        settings = f"{folder}.json"
        run("pelta", "init", "claude", "--file", settings, env=env)
        hooks = ["--settings", settings]
    this = str(uuid.uuid4())
    spent = []
    for prompt in prompts:
        which = ["--resume", this] if spent else ["--session-id", this]
        ended = run(
            "claude", "-p", prompt, *which, *hooks, "--model", MODEL, "--effort", "medium", "--output-format", "json",
            "--setting-sources", "project", "--strict-mcp-config", "--permission-mode", "acceptEdits",
            "--allowedTools", "Bash", "Read", "Edit", "Write", "Grep", "Glob", "--disallowedTools", "Agent", "--max-turns", "50",
            folder=folder, env=env, stdin=subprocess.DEVNULL, timeout=600,
        )
        spent.append(json.loads(ended.stdout))
    return folder, spent


def second(task, arm, time):
    name = f"{task}-{arm}-{time}"
    records = None
    if arm == "with":
        records = shutil.copytree(WORK / "records", WORK / f"{name}-records")
    folder, [spent] = session(name, [TASKS[task]["second"]], records)
    said = run(sys.executable, str(HERE / "check.py"), task, folder=folder).stdout.strip()
    print(f"{task:6} {arm:8} {said:6} {spent['duration_ms'] / 1000:.0f} s  ${spent['total_cost_usd']:.2f}", flush=True)
    return arm, said


shutil.copytree(HERE / "shop", SHOP)
run("git", "init", "-q", "-b", "main")
run("git", "add", "-A")
run("git", "-c", "user.name=trial", "-c", "user.email=trial@example.com", "commit", "-qm", "Start")
seconds = [(task, arm, time) for time in range(TIMES) for task in TASKS for arm in ("without", "with")]
for name in [f"{task}-first" for task in TASKS] + ["-".join(map(str, one)) for one in seconds]:
    run("git", "worktree", "add", "-q", "--detach", str(WORK / name))
with ThreadPoolExecutor(AT_ONCE) as pool:
    list(pool.map(lambda task: session(f"{task}-first", TASKS[task]["first"], WORK / "records"), TASKS))
    # What is left to the second task is what was learned, and not how the first one ended.
    for task in TASKS:
        run("git", "worktree", "remove", "--force", str(WORK / f"{task}-first"))
    print(run("pelta", "learned", env=ENV | {"PELTA_HOME": str(WORK / "records")}).stdout)
    ended = list(pool.map(lambda one: second(*one), seconds))
for arm in ("without", "with"):
    of_it = [said for which, said in ended if which == arm]
    print(f"{arm}: the failure came back in {of_it.count('again')} of {len(of_it)}")
print("kept:", WORK)
