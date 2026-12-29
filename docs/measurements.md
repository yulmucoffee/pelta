# Measurements

Step 0 of the design: measure before building. Each number says what ran, how often, and what
limits it. Rerun them with the commands in the [README](../README.md#run-the-measurements).

## Hook time

A harness starts `pelta hook <event>` as a new process on every event and waits for it, so this
time is added to every tool call of every agent. The design's target is 5 ms.

| Variant | Median | 95th | 99th | Slowest |
| --- | --- | --- | --- | --- |
| Reads the hook's JSON and exits | 1.03 ms | 1.15 ms | 1.35 ms | 1.69 ms |
| Also opens a local SQLite file read-only and reads the newest of 500 rows for one project by primary key (10,000 rows in the file) | 1.41 ms | 1.54 ms | 1.90 ms | 2.09 ms |

- 1,000 runs after 20 warm-up runs, three rounds each. The table shows the middle round; medians
  across rounds were 1.03 to 1.04 ms and 1.41 to 1.43 ms.
- Linux 6.18 x86_64, 4 virtual cores (Intel Xeon 2.30 GHz), release build, 2026-12-29.
- Starting any process from this machine costs about 0.9 ms (`/bin/true` from Python, median of
  1,000), so the hook's own work is about 0.1 ms without SQLite and 0.5 ms with it.
- Not measured: a cold first run; a hub that is not a local file.

On GitHub's hosted runners, 300 runs each, two runs of the `check` workflow on 2026-12-29. Medians,
with the 99th percentile in brackets:

| Runner | Does nothing | With the SQLite read, second run | With the SQLite read, first run |
| --- | --- | --- | --- |
| `ubuntu-latest` | 0.69 ms (0.79) | 1.10 ms (1.23) | 1.31 ms (1.43) |
| `macos-latest` (macos-26-arm64) | 1.99 ms (5.09) | 3.27 ms (5.69) | 2.62 ms (3.15) |
| `windows-latest` | 4.13 ms (4.80) | 5.17 ms (6.71) | 7.13 ms (8.91) |

- Starting a process and doing nothing already takes about 4 ms on the Windows runner, so a fixed
  5 ms target cannot hold there. The hook's own work, the difference between the two variants, was
  0.4 ms on Linux, 1.3 ms on macOS and 1.0 ms on Windows.
- Shared runners vary from run to run (Windows 5.17 and 7.13 ms for the same build), so these show
  the order of size, not a number to hold a release to.

## Binary size

| Build | Size |
| --- | --- |
| `pelta` with no dependencies | 0.28 MB |
| `pelta` with SQLite built in (`probe-sqlite`) | 2.13 MB |

Release profile: `opt-level = 3`, fat LTO, one codegen unit, `panic = "abort"`, stripped. Linux
x86_64, glibc. The design's target for the whole connector is 15 MB.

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
