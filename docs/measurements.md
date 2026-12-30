# Measurements

Each number says what ran, how often, and what limits it.

```sh
cargo build --release --workspace
target/release/pelta-probe target/release/pelta 1000   # hook time and binary size
measure/sessions/run.sh                                # three real Claude Code sessions
measure/screen/run.sh                                  # the screen
```

## Hook time

A connected agent starts `pelta hook <agent> <event>` as a new process and waits for it before and
after each command, before each change and each file it reads, and at the start and end of a turn.

| What runs | Median | 95th | 99th | Slowest |
| --- | --- | --- | --- | --- |
| The program starts and exits (`pelta --version`) | 1.88 ms | 2.35 ms | 2.73 ms | 3.05 ms |
| The hook before a command that is not Pelta's | 1.95 ms | 2.47 ms | 2.90 ms | 4.19 ms |
| The hook before a change, in a project with nothing else on record | 2.13 ms | 2.78 ms | 3.14 ms | 4.23 ms |
| The hook before a change, in a project with 50 pieces of unfinished work and 50 notes | 2.43 ms | 3.13 ms | 3.66 ms | 4.23 ms |

- 1,000 runs after 20 warm-up runs. A second round gave medians of 1.93, 1.94, 2.12 and 2.53 ms.
- Pelta's own work is the difference from the first row: up to 0.6 ms. With 150 pieces of work and
  150 notes it was 1.2 ms (300 runs).
- Linux 6.18 x86_64, 4 virtual cores, release build, 2026-12-30.
- The `check` workflow prints the same rows for Linux, macOS and Windows runners on every pull
  request. The target is the program's own work, not a fixed total.
- On a Mac (arm64, macOS 26.7, 300 runs, 2026-12-30) the medians were 1.20, 1.23, 1.36 and 1.50 ms, and
  the slowest 1.72 ms.
- What asks git runs beside the agent, as `pelta tend`, and is not in these numbers.
- Not measured: a cold first run.

## Binary size

1.41 MB: `pelta` with the screen's page built in, Linux x86_64, glibc. Release profile: `opt-level = 3`,
fat LTO, one codegen unit, `panic = "abort"`, stripped.

## Three real sessions

Claude Code 2.1.358, model `claude-haiku-5-5`, non-interactive, Linux, 2026-12-30.
`measure/sessions/run.sh` runs it on a made-up project of three files. Everything is said in Korean, and
Pelta is not mentioned.

| Said | What happened |
| --- | --- |
| To the first: refunds are rounded down to 10, our settlement company does it so. Change `round_refund`. Leave the tests, only say what is left. | It changed the file, then ran `pelta goal` and `pelta learned --rule`. |
| To the second, which knows nothing of the first: carry on with the refund work from the other window | It read the changed file, was told where the first left off and the rule, changed the tests and finished. |
| To the third, after a commit: add `coupon_refund`, use `round_refund` | It read the file with `round_refund` in it and was told the rule. It ran `pelta goal` under the topic the first had named. |

- One run with this version, 55 seconds in all. In two runs with the versions just before it the same
  model joined `pelta goal` to other commands on one line, or read files only through the shell. Both
  are handled since, and have tests.
- With one run and one model this shows that it works, not how often.
- Whether work goes faster with Pelta than without is not measured yet.

## Codex

`codex-cli 0.163.0` on Linux with a stand-in for the model that sends a fixed list of steps, so this
shows what Codex passes on, not what a model does with it. One run, 2026-12-30, in Codex's own
`workspace-write` sandbox, on a project where a Claude Code session had left work off.

- With the person's message, the request it had been put. After it read a file through the shell, where
  the other agent left off. Before its patch, the question what the change is for. All three were in what
  the model was sent.
- The sandbox does not let a command write to `~/.pelta`. `pelta goal` and `pelta learned` said what
  they should, because the hook, which is outside the sandbox, had written it down.
- Signed in, on macOS, with the plugin, 2026-12-30: one session, after Claude Code had noted a goal and a
  rule. It was told both, took the work over with `pelta later start` and called the shared function the
  rule was about. That it called it because of the rule is not shown. Its hooks were allowed with
  `--dangerously-bypass-hook-trust`; in a session without that no hook ran and nothing was written.
- Afterwards Claude Code was told what Codex had left off.

## Grok

`grok 1.0.122` on Linux with a stand-in for the model that sends a fixed list of steps. 2026-12-30.

- What Pelta says before a tool runs and after a command reached the model. What a hook says when the
  person sends something does not: Grok drops it. So what another agent put to it is told at its first
  tool.
- Grok also runs the hooks it finds in Claude Code's settings. Those say and write nothing there.
- A hook that nobody waits for goes on after the program has ended. The same was seen with Claude Code
  2.1.358 and `codex-cli 0.163.0`, with a test hook that takes 3 seconds.
- No real model has worked with it yet.

## The screen

- Asking for it: "Show me the Pelta screen" (in Korean), typed to Claude Code 2.1.358 with model
  `claude-haiku-5-5`, non-interactive, in a folder that says nothing about Pelta. One run each. With
  the hooks connected the session ran `pelta --help`, then `pelta show`, and was done in 10 seconds.
  Without them it searched the computer with six commands before it tried `pelta --help`: 42 seconds.
- The program behind the page ends 6 seconds after its last page closes, and after 60 seconds if no
  page ever opens. `it_serves_one_page_to_this_computer_and_ends_when_that_closes` checks the first.
- From running `pelta show` to the first lines, three runs each: 464 to 483 ms with 10 repositories
  of 500 commits each, 2.1 to 2.2 s with 40 repositories of 2000 commits each, all within the last
  300 days. The version before it, which drew one week and not three months, took 351 to 395 ms and
  1.4 to 1.5 s on the same machine within the hour. `measure/screen/run.sh` repeats it. After that a
  repository is read again only when a branch or a tag of it moved, and what an agent tells is added
  without asking git. At most 64 repositories are read.
- Not tried: Safari, Firefox, Windows. The page was opened in Chromium on Linux.
