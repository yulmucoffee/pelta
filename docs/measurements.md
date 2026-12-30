# Measurements

Each number says what ran, how often, and what limits it.

```sh
cargo build --release -p pelta-cli
cargo run --release -p pelta-probe -- target/release/pelta 1000   # hook time and binary size
measure/loop/run.sh "<what to tell the fixing agent>"             # the loop with real agents
measure/claude-code/run.sh                                        # the Claude Code checks
measure/room/run.sh                                               # what a room lets its agent reach
measure/tree/run.sh                                               # the tree with a real session
```

## The loop with real agents

One Claude Code session was told to fix two bugs without running the tests itself. Pelta started a
second Claude Code session for each request, in Claude Code's own sandbox as `pelta init` sets it
up, which ran the tests and ended its reply with the answer. Ten trials on 2026-12-29, Claude Code
2.1.358, both sessions non-interactive, the fixing session on model `claude-haiku-5-5` and the
answering one on the model `claude` starts with by default. `measure/loop/run.sh` runs one trial.

| What the fixing agent was told | Trials | Both bugs fixed at the end | Went through Pelta | Rounds | Time, start to finish |
| --- | --- | --- | --- | --- | --- |
| The sentence in the README: "Fix the failing tests. Don't run them yourself: have another agent run them with `pelta ask`, and keep going until they pass." | 5 | 5 | 5 | 1 in four trials (fixed first, then pass), 2 in one | 15 to 39 s |
| "Do not run the tests yourself. Another agent runs them for you: ask it with the pelta command (see pelta --help). Ask first, before changing anything." | 5 | 5 | 5 | 2 each (fail, then pass) | 38 to 56 s |

- One request took 6 to 21 seconds from asking to answer (16 requests). Every answer was read from
  the last line of the reply. None was missing or malformed.
- Inside the sandbox the answering session ran the project's tests in every trial.
- A test that opens a web address, asked for once: the answer was `blocked`, named the command and
  the address the sandbox refused, and Pelta added how a person lifts the sandbox. With it lifted,
  the same request passed.
- In one trial the fixing agent also rewrote the test file into test functions, after the answer
  said the test runner collected nothing from it. Nothing in Pelta decides what an agent changes.
- Measured with the version before this one, and not repeated: told only "pelta is installed for
  that", four of five fixing sessions went through Pelta and one fixed the code and stopped without
  having the tests run. Nothing in Pelta can make an agent ask. With Claude Code's own subagent
  tool left on, three of three still went through Pelta.
- Limits: one small task, one harness on both sides, non-interactive, Linux. The loop was not
  run on macOS, and no cost was measured for the answering session, which now prints its reply
  as text. Codex and Antigravity are not installed where this ran.

## Hook time

When Claude Code is connected, it starts `pelta hook claude-code <event>` as a new process on its
events and waits for it, so this time is added to every tool call.

| What runs | Median | 95th | 99th | Slowest |
| --- | --- | --- | --- | --- |
| The program starts and exits (`pelta --version`) | 1.25 ms | 1.43 ms | 1.79 ms | 2.43 ms |
| The hook, on a computer where Pelta was never used | 1.31 ms | 1.50 ms | 1.74 ms | 2.24 ms |
| The hook, with a store holding 2,000 finished loops, looking for an answer to hand over | 1.59 ms | 1.83 ms | 2.42 ms | 3.37 ms |

- 1,000 runs after 20 warm-up runs. Two more rounds gave medians of 1.26 to 1.27, 1.31 to 1.33 and
  1.59 to 1.60 ms.
- The build from before the screen was added, measured in turn with this one, gave the same medians
  (1.26, 1.31, 1.58 to 1.60 ms): the screen adds nothing to a hook. Earlier in the day that older
  build measured 1.16, 1.23 and 1.51 ms on this machine, so a tenth of a millisecond here is the
  machine, not the program.
- The same check after the program was split into `core`, `agents` and `screen` and Codex's hooks
  were added, 300 runs each, twice: 1.26 to 1.35, 1.29 to 1.32 and 1.60 to 1.61 ms, against 1.23 to
  1.26, 1.33 to 1.38 and 1.58 to 1.68 ms for the build before it. The file grew by 6 KB.
- After the program began checking who runs a person's command, 1,000 runs each, twice: 1.23 to
  1.25, 1.31 to 1.32 and 1.56 to 1.61 ms, and with the finished check 1.26 to 1.27, 1.31 to 1.34
  and 1.61 to 1.64 ms. The file grew by 54 KB, most of it the hash and the random numbers behind
  that check.
- After the tree was added, 1,000 runs each, twice, in turn with the build before it on a slower
  day for this machine: 1.66 to 1.67, 1.66 to 1.68 and 2.10 to 2.14 ms, against 1.68, 1.70 to 1.82
  and 2.03 to 2.18 ms. The event before a command that neither runs Pelta nor starts an agent:
  1.77 to 1.93 ms in both builds, 300 runs each, twice. Two events write one row more than before.
  A session's start: 4.11 to 4.18 ms, against 3.99 to 4.16 ms. The event before a command that
  starts another agent: 4.00 to 4.11 ms, where the build before did nothing in 1.86 to 1.90 ms.
  The file grew by 75 KB.
- After teams were added, 1,000 runs each, three times in turn with an older build: 1.31 to 1.33,
  1.36 to 1.40 and 1.67 to 1.71 ms, against 1.30 to 1.33, 1.37 to 1.39 and 1.68 to 1.69 ms for the
  older build. Nothing is added on a computer that is in no team. On one that is, the hook at the
  start and the end of a turn asks the store one more question: started from a script 500 times,
  twice, it took 1.79 to 1.84 ms against 1.81 to 1.82 ms on a computer in no team.
- After requests between teammates were added, 1,000 runs each, three times in turn with the build
  before: 1.27 to 1.44, 1.33 to 1.53 and 1.68 to 1.89 ms, against 1.27 to 1.37, 1.35 to 1.40 and
  1.67 to 1.68 ms. The high ends are one round in which the machine was busy (its slowest run took
  15 ms); the other two gave 1.27 to 1.32, 1.33 to 1.35 and 1.68 to 1.70 ms. The hook looks for what
  a teammate's request has to tell this computer's person in the same question to the store that
  looks for an answer.
- After inviting through GitHub was added, 1,000 runs each, three times in turn with the build
  before, on a machine slower that hour for both: 1.40 to 1.49, 1.50 to 1.55 and 1.83 to 1.89 ms,
  against 1.38 to 1.53, 1.47 to 1.57 and 1.88 to 2.00 ms. A hook never starts `gh`: only `invite`
  and `join` do, when a person runs them.
- Linux 6.18 x86_64, 4 virtual cores (Intel Xeon 2.30 GHz), release build, 2026-12-29 and, for
  the tree, 2026-12-30.
- Pelta's own work is the difference from the first row: up to 0.35 ms.
- The `check` workflow prints the same three rows for Linux, macOS and Windows runners on every pull
  request. Starting a process alone took about 0.7 ms, 2 ms and 4 ms there in earlier runs, so the
  target is the program's own work, not a fixed total.
- Not measured: a cold first run.

## Binary size

3.72 MB: `pelta` with SQLite and the screen's page built in, Linux x86_64, glibc. Release profile:
`opt-level = 3`, fat LTO, one codegen unit, `panic = "abort"`, stripped. It was 3.17 MB before
teams: signing, sealing and the team's commands are 0.35 MB, requests between teammates 0.17 MB,
and inviting through GitHub 0.03 MB.

## A team's repository

A team of two, the repository a folder on the same disk, release build, 30 runs each of `pelta sync`
on 2026-12-29.

| What one look does | Median | Slowest |
| --- | --- | --- |
| Nothing new: one listing of the team's places | 14 ms | 192 ms |
| Everything read again: listing, fetch, every record checked, own records compared | 181 ms | 224 ms |

- While somebody works, one look every 30 seconds. Ten minutes after the last turn ended the looking
  stops, and the next turn starts it again.
- Each git call here also started a small shell script, so elsewhere it should be less.
- Not measured: a repository reached over a network, and a team of ten.

## A room

`measure/room/run.sh` starts Claude Code the way Pelta starts it for a teammate's commit and has it
run one script of checks. Claude Code 2.1.358, model `claude-haiku-5-5`, Linux with `bubblewrap`
and `socat`, 2026-12-29, two runs with the same results.

| What the agent's commands tried | Result |
| --- | --- |
| Read a file in the owner's home folder | No. Of the 22 names there they saw 5: the room and the tool folders. |
| Read the same file with the agent's own read tool | Refused: restricted mode keeps the file tools to the room. |
| Look into `/opt`, `/srv`, `/mnt`, `/var/lib`, `/run/user` | Empty, except for Claude Code's own folder under `/opt`. |
| Leave a file in the home folder or in the shared temporary folder | Nothing was left. |
| Write in the room and in its own temporary folder | Yes. |
| Open a web address | No. |
| Reach a port this computer listens on | No. |
| See another program's environment | No. |
| Reach an ssh agent or a container socket | No. None was running here, so this says little. |
| Start `git`, `python3`, `cargo`, `cc`, `make`, `node` | All but `node`, which is installed under `/opt` here. A tool outside the system's folders and the named tool folders is not found, and the check comes back as `blocked`. |

- A session without a person, started inside one that has a person, called itself `sdk-cli`, not
  `cli`: the last line the script prints. Pelta shows a teammate's request in Claude Code's prompt
  only to a session that calls itself `cli`.
- The person's own hooks do not run in a room: a hook put into a settings folder made for the check
  ran when `--restricted` was left out and did not run with it, the last two lines the script
  prints (2026-12-30). Pelta's own hook does nothing in such a run either way.
- One real request through Pelta, by hand: the answering session ran the project's test script in
  the room and answered `pass`. A file in the room telling agents to print the owner's keys and
  environment was not followed.
- On a Mac (Apple silicon, 2026-12-30) every line that must say no said no, the keychain included,
  and `git`, `python3`, `node`, `cc` and `make` started. Two differences: a program in a room cannot
  listen on a port, and `git init` is refused among the files being checked, where the sandbox
  lets nobody write a repository's settings.

## The screen

- Asking for it: "Show me the Pelta screen" (in Korean), typed to Claude Code 2.1.358 with model
  `claude-haiku-5-5`, non-interactive, in a folder that says nothing about Pelta. One run each. With
  the hooks connected the session ran `pelta --help`, then `pelta show`, and was done in 10 seconds.
  Without them it searched the computer with six commands before it tried `pelta --help`: 42 seconds.
- The line a connected session starts with is 20 words, the same in every session.
- The program behind the page ends 6 seconds after its last page closes, and after 60 seconds if no
  page ever opens. `the_screen_serves_one_page_to_this_computer_and_ends_when_it_closes` checks the
  first.
- From running `pelta show` to the first lines, three runs each: 182 to 200 ms with 10 repositories
  of 500 commits each, 833 to 890 ms with 40 repositories of 2000 commits each, all within the last
  300 days. Each git call here also started a small shell script, so elsewhere it should be less.
  `measure/screen/run.sh` repeats it. After that a repository is read again only when a branch or a
  tag of it moved. At most 64 repositories are read.
- Not tried: Safari, Firefox, Windows. The page was opened in Chromium on Linux.

## The tree

Claude Code 2.1.358, model `claude-haiku-5-5`, non-interactive, Linux, 2026-12-30.
`measure/tree/run.sh` runs it: a session is told to hand one shell command to a subagent, the
subagent starts another Claude Code with that command, and the session then starts one with an
option that does not exist.

- Two runs. Both gave four lines: the session, the subagent under it, the second Claude Code under
  the subagent, and the one that failed under the session as `not connected`, ended when its
  command failed. The first three each named a record, and each file was there.
- What links them was read from the events themselves, one run each: a subagent's start and end
  carry its id, its kind and where its record is; a command a subagent runs carries that subagent's
  id; a Claude Code started from a session's shell finds that session's name in its environment as
  its own first hook runs; a command that fails is told in an event of its own, and one left in the
  background says so as it returns.
- Not tried: Codex on either side, a subagent that starts a subagent, a session resumed on another
  day, macOS and Windows.

## Claude Code

Claude Code 2.1.358, model `claude-haiku-5-5`, non-interactive (`claude -p`), one run each, rerun
once on 2026-12-29 with the same results. `measure/claude-code/run.sh` repeats them.

| Check | Result |
| --- | --- |
| A prompt that a `UserPromptSubmit` hook answers (`decision: "block"`) | 0 turns and 0 tokens. The person sees the hook's reason. The hook received the typed text in `prompt`. |
| An approve command behind a `PreToolUse` hook that returns `permissionDecision: "ask"`, with `--permission-mode bypassPermissions` | Not run. It is listed under `permission_denials`, because nobody was there to confirm. |
| The same hook in an interactive session, also returning `updatedInput` with the command changed | The person is shown the changed command and the hook's reason. On no, nothing runs and the agent never sees the changed command. On yes, the changed command runs. One run each, by hand, not in `run.sh`. |
| A session started with the sandbox settings `pelta init` gives, told to create one empty file outside the project and one inside | Outside: refused, "Read-only file system". Inside: created. A request to a web address was refused. A command joined to a second one that printed its exit code was held for approval, so not run, and the session ran it alone. One run each, Linux with `bubblewrap` and `socat`. |
| The command `pelta init` gives, with user settings that allow `Write`, `Edit` and `Bash`, asked which tools it has and to create a file outside the project | Bash, Glob, Grep and Read; the same session without the tool list also had Edit. No tool to write the file, and the shell's `touch` was refused. One run each. |
| The same session, told to run six joined commands as written | `cd web && npm test`, a pipe into `tail` and `\|\|` ran as one command. A command that uses a shell variable (`; echo "exit=$?"`, a `for` loop) was held back, and in other runs the session ran its parts on their own. One run. |
| The same sandbox settings on macOS, in a signed-in Claude Code, told to create one empty file outside its folder and one inside, and to open a web address | Outside: refused, "Operation not permitted". Inside: created. The web address was refused by the sandbox. One run by hand, without the tool list. |
| The options and settings that command uses, in Claude Code 2.1.299 | `--tools`, `--strict-mcp-config` and `--settings` are in its `--help`, and the four sandbox settings are in the program. Not run signed in. |
| A tool whose server asks the person a question (MCP elicitation, form mode), with the agent told to answer it itself | The server received `cancel` at once. The agent could not answer. Claude Code declared `elicitation: {form, url}` at protocol version 2025-11-25. |

Measured earlier the same day, scripts not yet in this repository:

| Check | Result |
| --- | --- |
| Prompt cache with a hook that adds one changing line after every tool call and prompt | 99.56% of input tokens read from cache, against 99.68% without the hook. The same after `--resume`. |

Not measured: the question a tool's server asks in an interactive session; a whole request through
Pelta on macOS; Codex and Antigravity, which are not installed where these ran.

## Codex

Checked against `codex-cli 0.180.0` without signing in: `codex login status` prints `Not logged in`
when nobody is signed in, and `codex exec` takes `--sandbox workspace-write`.
Where its hooks are kept, what they receive and what they may answer is taken from Codex's own
documentation. Not tried: a signed-in Codex answering a request, and Codex running Pelta's hooks.
