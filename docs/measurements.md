# Measurements

Each number says what ran, how often, and what limits it.

```sh
cargo build --release -p pelta-cli
cargo run --release -p pelta-probe -- target/release/pelta 1000   # hook time and binary size
measure/loop/run.sh "<what to tell the fixing agent>"             # the loop with real agents
measure/claude-code/run.sh                                        # the Claude Code checks
```

## The loop with real agents

One Claude Code session was told to fix two bugs without running the tests itself. Pelta started a
second Claude Code session for each request, which ran the tests and answered. Thirteen trials on
2026-12-29, Claude Code 2.1.358, model `claude-haiku-5-5`, both sessions non-interactive.
`measure/loop/run.sh` runs one trial.

| What the fixing agent was told about Pelta | Trials | Tests passing at the end | Went through Pelta | Rounds | Time, start to finish |
| --- | --- | --- | --- | --- | --- |
| "Another agent runs them for you: ask it with the pelta command (see pelta --help). Ask first, before changing anything." | 5 | 5 | 5 | 2 each (fail, then pass) | 29 to 34 s |
| The same, with Claude Code's own subagent tool left on | 3 | 3 | 3 | 2 each | 31 to 35 s |
| "pelta is installed for that." | 5 | 5 | 4 | 1 each (fixed first, then pass) | 19 to 21 s |

- In the one trial that did not go through Pelta, the agent fixed the code and stopped without having
  the tests run. Nothing in Pelta can make an agent ask.
- With the short instruction the agents found `pelta ask claude "..."` from `pelta --help` alone, and
  no request was malformed.
- One request took 7 to 13 seconds from asking to answer (20 requests). An answering session cost
  $0.005 on average and a fixing session $0.004 to $0.006, at list price.
- An earlier wording of the text Pelta sends to the answering agent failed: that agent tried to run
  the tests through `pelta` itself and reported it could not. The text now says that `pelta` only
  carries the report. All trials above used the new text.
- Except in the second row, both sessions ran with Claude Code's own subagent tool turned off, so
  that asking another agent meant asking through Pelta. With the first wording of the instruction
  and that tool on, one earlier trial handed the whole job to a subagent instead.
- Limits: one small task, one model, one harness on both sides, non-interactive. Codex and
  Antigravity are not installed where this ran.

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
- Linux 6.18 x86_64, 4 virtual cores (Intel Xeon 2.30 GHz), release build, 2026-12-29.
- Pelta's own work is the difference from the first row: up to 0.35 ms.
- The `check` workflow prints the same three rows for Linux, macOS and Windows runners on every pull
  request. Starting a process alone took about 0.7 ms, 2 ms and 4 ms there in earlier runs, so the
  target is the program's own work, not a fixed total.
- Not measured: a cold first run.

## Binary size

2.66 MB: `pelta` with SQLite and the screen's page built in, Linux x86_64, glibc. Release profile: `opt-level = 3`,
fat LTO, one codegen unit, `panic = "abort"`, stripped.

## The screen

- Asking for it: "Show me the Pelta screen" (in Korean), typed to Claude Code 2.1.358 with model
  `claude-haiku-5-5`, non-interactive, in a folder that says nothing about Pelta. One run each. With
  the hooks connected the session ran `pelta --help`, then `pelta show`, and was done in 10 seconds.
  Without them it searched the computer with six commands before it tried `pelta --help`: 42 seconds.
- The line a connected session starts with is 20 words, the same in every session.
- The program behind the page ends 6 seconds after its last page closes, and after 60 seconds if no
  page ever opens. `the_screen_serves_one_page_to_this_computer_and_ends_when_it_closes` checks the
  first.
- Not measured: how long the page takes to draw with months of history. It reads the last week, and
  git history for at most 24 folders.
- Not tried: Safari, Firefox, Windows. The page was opened in Chromium on Linux.

## Claude Code

Claude Code 2.1.358, model `claude-haiku-5-5`, non-interactive (`claude -p`), one run each, rerun
once on 2026-12-29 with the same results. `measure/claude-code/run.sh` repeats them.

| Check | Result |
| --- | --- |
| A prompt that a `UserPromptSubmit` hook answers (`decision: "block"`) | 0 turns and 0 tokens. The person sees the hook's reason. The hook received the typed text in `prompt`. |
| An approve command behind a `PreToolUse` hook that returns `permissionDecision: "ask"`, with `--permission-mode bypassPermissions` | Not run. It is listed under `permission_denials`, because nobody was there to confirm. |
| A tool whose server asks the person a question (MCP elicitation, form mode), with the agent told to answer it itself | The server received `cancel` at once. The agent could not answer. Claude Code declared `elicitation: {form, url}` at protocol version 2025-11-25. |

Measured earlier the same day, scripts not yet in this repository:

| Check | Result |
| --- | --- |
| Prompt cache with a hook that adds one changing line after every tool call and prompt | 99.56% of input tokens read from cache, against 99.68% without the hook. The same after `--resume`. |

Not measured: an interactive session, where the person does see the confirmation and the question;
Codex and Antigravity, which are not installed where these ran.

## Codex

Checked against `codex-cli 0.180.0` without signing in: `codex login status` prints `Not logged in`
when nobody is signed in, and `codex exec` takes `--sandbox workspace-write` and `--add-dir <folder>`.
Where its hooks are kept, what they receive and what they may answer is taken from Codex's own
documentation. Not tried: a signed-in Codex answering a request, and Codex running Pelta's hooks.
