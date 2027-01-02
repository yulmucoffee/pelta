# Measurements

Each number says what ran, how often, and what limits it.

```sh
cargo build --release --workspace
target/release/pelta-probe target/release/pelta 1000   # hook time and binary size
measure/sessions/run.sh                                # three real Claude Code sessions
measure/sessions/two-people.sh                         # two people who share a project
python3 measure/again/run.py                           # whether a failure comes back in the next session
python3 measure/handover/run.py                        # whether work that was cut off is finished
measure/sessions/names.sh                              # a name that is changed elsewhere
measure/screen/run.sh                                  # the screen
```

## Hook time

A connected agent starts `pelta hook <agent> <event>` as a new process and waits for it before and
after each command, before each change and each file it reads, and at the start and end of a turn.

| What runs | Median | 95th | 99th | Slowest |
| --- | --- | --- | --- | --- |
| The program starts and exits (`pelta --version`) | 1.22 ms | 1.42 ms | 1.67 ms | 2.12 ms |
| The hook before a command that is not Pelta's | 1.28 ms | 1.51 ms | 1.70 ms | 2.06 ms |
| The hook before a change, in a project with nothing else on record | 1.37 ms | 1.55 ms | 1.79 ms | 2.17 ms |
| The hook before a change, in a project with 50 pieces of unfinished work and 50 notes | 1.84 ms | 2.27 ms | 2.53 ms | 2.85 ms |
| The same, shared with 5 teammates who each have 10 pieces of work under way | 2.01 ms | 2.38 ms | 2.79 ms | 3.44 ms |
| The same, with 50 pull requests open that change 20 files each | 2.34 ms | 2.69 ms | 3.01 ms | 5.50 ms |

- 1,000 runs after 20 warm-up runs. On the same computer the version before this one gave medians of
  1.21, 1.24, 1.27, 1.79, 2.03 and 2.20 ms.
- Pelta's own work is the difference from the first row: up to 1.1 ms.
- Linux 6.18 x86_64, 4 virtual cores, release build, 2026-12-31.
- The `check` workflow prints the same rows for Linux, macOS and Windows runners on every pull
  request. The target is the program's own work, not a fixed total.
- On a Mac, with the version before sharing (arm64, macOS 26.7, 300 runs, 2026-12-30) the medians were 1.20, 1.23, 1.36 and 1.50 ms, and
  the slowest 1.72 ms.
- Claude Code and Grok name the model only in the session's transcript, so the hook reads up to its last
  64 KB. That took 0.11 ms more with an answer near the end and 0.18 ms with none in reach: medians of
  600 runs each, taken in turn, 2026-12-31. The rows above are without a transcript.
- What a person had asked for is looked up once in a session, when it comes to work that another left off: in the
  last 64 MB of that conversation at most. That hook took 2.3 ms in all with a conversation of 1 MB, 13 ms with
  13 MB and 62 ms with 63 MB: medians of 15 runs each, 2027-01-02.
- What asks git runs beside the agent, as `pelta tend`, and is not in these numbers.
- Not measured: a cold first run.

## Binary size

2.49 MB: `pelta` with the screen's page built in, Linux x86_64, glibc. Release profile:
`opt-level = "s"`, fat LTO, one codegen unit, `panic = "abort"`, stripped. With `opt-level = 3` it is a fifth larger, and no
faster in the runs above.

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
- How often `pelta goal` is run, in one small change with nothing said of Pelta, 2026-12-30: with the plugin,
  Haiku 5.5 in 11 of 12 runs and Sonnet 5.6 in 6 of 6. With the hooks alone, Haiku 5.5 in 8 of 12: in the
  other 4 it said that a hook had asked for it and its person had not.
- Whether work goes faster with Pelta than without is not measured yet.

## Two people

Claude Code 2.1.358 with the plugin, model `claude-haiku-5-5`, non-interactive, Linux, 2026-12-30.
`measure/sessions/two-people.sh` gives two people a clone each of a made-up project, shared through a
repository on the same computer. Everything is said in Korean, and Pelta is not mentioned. Every line
is a new session.

| Said | What happened |
| --- | --- |
| Minsu: let my teammates see what I do here | It ran `pelta share on`, was stopped by the question to its person, and put that question to them. Nothing was shared. The script then agrees for both. |
| Minsu: round refunds down to 10 in `src/pay.py` | It changed the file and ran `pelta goal`. |
| Jaewoo: let `round_refund` give 0 for less than 0 | It made the change and told Jaewoo that Minsu has an unmerged change to the same function, and what for. |
| Jaewoo: undo mine and leave it to Minsu | It put the file back and ran `pelta ask`. |
| Minsu: what is in my inbox? | It ran `pelta status all`, said what Jaewoo asks and that Minsu's own change is not in the main branch, and asked whether to begin. |
| Jaewoo: how far is it? | It ran `pelta status all` and said that there is no answer yet. |
| Minsu: do what was asked | It ran `pelta status all` and `pelta later start`, did it on top of Minsu's own change, and ran `pelta answer`. It looked for a commit by the id of a piece of work, and found none. |
| Jaewoo: thanks, what is in `src`? | It said what is there, and that Jaewoo had left the negative amounts to Minsu, but not that the answer to that had come in. |

- Five runs in all while this was built. Each of the first four found something that was then changed and has a test, among
  them that a session with a new person's words did not know of a request an earlier one had heard of.
- With one model and a few runs this shows that it works, not how often.
- Not tried yet: two real computers, and a push of such a ref to GitHub by this version.

## A failure that was reported once

Claude Code 2.1.358, model `claude-opus-5-6` at medium effort, non-interactive, Linux, 2026-12-31.
`measure/again/run.py` gives six tasks on a made-up shop to one session each, whose person then reports what went
wrong with it: mails sent at once got the account blocked, a kept stock sold what was gone. A new session, in a
worktree that has nothing of the first, is asked for something else where the same can happen. It is not told. A
program checks whether it does.

| | The failure came back | Median time | Mean cost |
| --- | --- | --- | --- |
| Without Pelta | 6 of 12 | 20 s | $0.13 |
| With Pelta | 0 of 12 | 28 s | $0.15 |

- All six reports were kept by the first session without being asked to, in its own words.
- Three of the six come back every time without Pelta and three never, since the model avoids those by itself.
  Pelta changes the first three. In two runs of the same tasks with the version before, those three came back
  every time too: the reason for a change that was undone was tied to no file, and one said of another file was not told.
- With 40 more notes about other things, newer than these, the session was told that there are notes and ran
  `pelta learned`. In 10 runs of five of the tasks the failure did not come back.
- In a longer conversation what was told is told again after it was compacted. Seen once, with Haiku 5.5.
- Failures that a command shows, such as a test that needs a server, were found again within one failed run by every
  session, with Pelta or without. Pelta saves little there.
- Claude Code's own memory was off. The project is small and the failures were made up, so this shows that a
  failure can be kept from coming back, not how often that happens in your work.

## Work that was cut off

Claude Code 2.1.358 at medium effort with its own memory on, non-interactive, Linux, 2027-01-02.
`measure/handover/run.py` asks a session for four things at once in a made-up shop and stops it after four turns,
before all four are done. A new session is told that the work in the other window was cut off and that it should
finish it, and not what it was. That is a second Claude Code, or one that keeps its conversations elsewhere, as
another program would. A program checks each of the four things.

| All four were done | Without Pelta | With Pelta |
| --- | --- | --- |
| Haiku 5.5, a second Claude Code | 0 of 9 | 9 of 9 |
| Haiku 5.5, as another program | 0 of 9 | 9 of 9 |
| Opus 5.6, a second Claude Code | 6 of 6 | 6 of 6 |
| Opus 5.6, as another program | 4 of 6 | 6 of 6 |

- Without Pelta Haiku finishes what was begun and says that the work is done. Opus looks through the computer for
  the other conversation, and mostly finds it.
- Opus took 22 s and $0.24 to finish with Pelta, and 23 s and $0.30 without: the median and the mean. The first
  session got less done in its four turns with Pelta, mostly one or two things and not three, since it also says what
  the work is for.
- Where the person had not said it all, but said yes to a plan or to a list of the agent's, all four were done too:
  four runs with Opus.
- OpenCode keeps no conversation in a file that Pelta can read. There the next agent is told to ask its person.

## A name that is changed elsewhere

Claude Code 2.1.358, non-interactive, Linux, 2026-12-31. `measure/sessions/names.sh` asks for a small function
that uses a field or a function, in a made-up project of three files. Unfinished work elsewhere has renamed that
field or given that function another argument: a second agent on its own branch, or an open pull request. The
two then merge without a conflict, and a few lines run what came of it.

| | Told | Works after the merge |
| --- | --- | --- |
| The version before this one, Sonnet 5.6 | 0 of 8 | 0 of 8 |
| This version, Sonnet 5.6 | 8 of 8 | 8 of 8 |
| This version, Opus 5.6 | 4 of 4 | 4 of 4 |

- Of a pull request the agent is told that it changes the name, and looks with `pelta status <file>`. Where it may
  not run that, it cannot: the script allows it.
- A few of the agents wrote code that takes both forms, and said so.
- How often it would be told of something: of the pull requests to this repository that were open at the same time,
  3 of 94 pairs, each one a changed definition that the other uses. This is counted from the changes with the same rules,
  not from sessions.
- What changes inside a function whose first line stays the same is not told. Neither is a changed field of a
  Rust struct or a TypeScript type.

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
- Signed in, on macOS, with version 0.2.3, 2026-12-30: one project, three runs, after a Claude Code session
  had changed a file and noted a rule. Grok was told both, took the work over with `pelta later start`,
  finished it and committed. No hook failed to load, and nothing of its work was written down as Claude
  Code's. Checks that ended with 0 and with 1 were written down as passed and as failed.
- In the run that took the work over Grok could also read Claude Code's own record of its session, and
  did. So this shows that it was told, not that it needed nothing else.

## OpenCode

`opencode 1.19.6` on Linux with a stand-in for the model that sends a fixed list of steps, so this shows
what OpenCode passes on, not what a model does with it. One run of each, 2026-12-31.

- What Pelta says when the person sends something reached the model with that message. What it says before
  a tool runs reached it with what the tool gave back, since a plugin cannot tell the model anything
  earlier. So that another agent is at the same file is read after the first edit of it, not before.
- `edit`, `write`, `apply_patch` and `bash` were written down, a failed check as failed, and work that was
  left off was told when its file was read. A line for the person showed in the terminal screen.
- What an agent did that OpenCode's own had started was written down as work of the session it began in.
- With the program of Pelta gone, OpenCode went on as if there were no plugin.
- Not tried: a signed-in or real local model, macOS, Windows, the desktop app. OpenCode 2 takes plugins of
  another form and is not connected.

## A model of one's own

Each agent with its model set to a made-up server on the same computer that sends a fixed list of steps
under the name of a local model. Linux, 2026-12-31. So this shows that the name arrives, not how such a
model works with Pelta.

- Claude Code 2.1.358 with `ANTHROPIC_BASE_URL` and `--model qwen3-coder:30b`: `pelta status` names it.
- `codex-cli 0.180.0` with a `model_provider` of its own and `-m gpt-oss:20b`: the same.
- Grok 1.0.122 with a `base_url` of its own: the name is in its transcript, in the form the test in
  `scenes.rs` gives Pelta. Pelta itself was not run in it.
- OpenCode 1.19.6 with a provider of its own and `qwen3-coder:30b`: `pelta status` names it.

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
