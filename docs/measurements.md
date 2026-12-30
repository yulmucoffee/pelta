# Measurements

Each number says what ran, how often, and what limits it.

```sh
cargo build --release --workspace
target/release/pelta-probe target/release/pelta 1000   # hook time and binary size
measure/screen/run.sh                                  # the screen
```

## Hook time

A connected agent starts `pelta hook <agent> <event>` as a new process on its events and waits for
it, so this time is added to every change it makes.

| What runs | Median | 95th | 99th | Slowest |
| --- | --- | --- | --- | --- |
| The program starts and exits (`pelta --version`) | 1.35 ms | 1.60 ms | 1.83 ms | 3.27 ms |
| The hook before a change, on a computer where Pelta was never used | 1.38 ms | 1.65 ms | 1.91 ms | 4.32 ms |
| The hook before a change, in a shared project with 60 sessions on record | 2.14 ms | 2.59 ms | 2.91 ms | 4.52 ms |
| The hook after a change, in the same project | 1.98 ms | 2.36 ms | 2.65 ms | 7.45 ms |

- 1,000 runs after 20 warm-up runs. Two rounds with the build before this one gave medians of 1.29 to
  1.30, 1.31 to 1.32, 2.07 to 2.08 and 1.93 to 2.05 ms.
- Linux 6.18 x86_64, 4 virtual cores (Intel Xeon 2.30 GHz), release build, 2026-12-30.
- Pelta's own work is the difference from the first row: up to 0.8 ms.
- No teammate had changes in these runs. Where one has changed the same file, the hook starts git
  once to see whether your branch already holds their commit.
- The `check` workflow prints the same rows for Linux, macOS and Windows runners on every pull
  request. The target is the program's own work, not a fixed total.
- Not measured: a cold first run.

Through the plugin a shell script finds the program first. The hook before a change, started by a
shell as Claude Code does it, took 3.30 and 3.39 ms (medians of 300 runs) against 2.62 and 2.75 ms
without the script.

That no hook waits for the repository is tested, not measured:
`a_repository_that_does_not_answer_holds_no_hook_up`.

## Binary size

1.28 MB: `pelta` with the screen's page built in, Linux x86_64, glibc. Release profile: `opt-level = 3`,
fat LTO, one codegen unit, `panic = "abort"`, stripped. 0.2.2 was 3.17 MB, most of it SQLite.

## With a real agent

Claude Code 2.1.358 on Linux with model `claude-haiku-5-5`, in its default permission mode, one run, as two people with a home
folder and a clone each. The shared repository was a folder on the same computer. Everything was said
in Korean, and no command was typed.

| Said | What happened |
| --- | --- |
| "Share this" | It ran `pelta sync on`. Claude Code asked first, with what others would see. |
| "The total is wrong for decimals, fix it" | It changed the file, then said what the change was for. |
| "Ask Jaewoo to run the payment test" | It ran `pelta ask` and found Jaewoo by a name written in another alphabet. |
| Anything, by the one who was asked | The request stood under their words, and the agent said in one line that there was one. |
| "What is in my inbox?" | It read the request out and asked whether to do it. |
| "Do what was asked" | It ran the test and answered. |
| "What do I have to do?" | It told the answer and what was left. |
| "Add a coupon to the total" | Before its first change it heard that the other was changing that file, went on, and said so at the end. |

- News came at the second thing they typed after it was sent: the first one starts the look for it.
- "Let's look at this project together with Pelta" was taken for a wish to see how things stand. A
  session now hears how to share while a project is not shared: tried again, it still did not run
  `pelta sync on`, but offered it.
- The same was then said with the plugin in place of the hooks, installed from a folder: sharing,
  asking, the inbox and doing what was asked went the same way, and each thing was told once. The
  first time, the agent of one of the two asked in words before it ran `pelta sync on`. After a change
  to the skill, "share this" and "let's look at this project together with Pelta" both led straight
  to Claude Code's own question.
- Codex 0.180.0 takes the same plugin. Without a sign-in, and with a stand-in for the model that only
  wrote down what it was sent, its hooks ran and both their words and the skill were in the request.
- Not tried: the plugin from GitHub or in the desktop app, two computers, a repository on GitHub, macOS, Windows, a signed-in Codex.

## The screen

- Asking for it: "Show me the Pelta screen" (in Korean), typed to Claude Code 2.1.358 with model
  `claude-haiku-5-5`, non-interactive, in a folder that says nothing about Pelta. One run each. With
  the hooks connected the session ran `pelta --help`, then `pelta show`, and was done in 10 seconds.
  Without them it searched the computer with six commands before it tried `pelta --help`: 42 seconds.
- The program behind the page ends 6 seconds after its last page closes, and after 60 seconds if no
  page ever opens.
- From running `pelta show` to the first lines, three runs each: 260 to 270 ms with 10 repositories
  of 500 commits each, 926 to 950 ms with 40 repositories of 2000 commits each, all within the last
  300 days. Each git call here also started a small shell script, so elsewhere it should be less.
  `measure/screen/run.sh` repeats it. After that a repository is read again only when a branch or a
  tag of it moved. At most 64 repositories are read.
- Not tried: Safari, Firefox, Windows. The page was opened in Chromium on Linux.
