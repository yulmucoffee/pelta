# Pelta

[한국어](README.ko.md)

Your coding agents work in the same project and know nothing of each other. Pelta gives them one
memory: what each is working on, where it left off, and what it learned.

You keep using Claude Code, Codex, Grok and OpenCode as you do now. There is no account, no server and nothing
running in the background. A model is asked for one thing only: your own Claude Code [sorts and
names](#ask-your-agent) older work for the page. Pelta is one program of 2.5 MB.

## Install

Tell the agent you already use:

> Install https://github.com/yulmucoffee/pelta

That is all. It works from there on, in Claude Code in that same conversation. Where others work in the project
too, you are asked once whether to see each other's progress. A teammate joins with the same line.

Or do it yourself, on macOS or Linux, or on Windows in Git Bash, where Claude Code runs its commands:

```sh
curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh
```

It connects the agents that are on your computer. From version 0.2.3 on you can have it as
a plugin in Claude Code and Codex instead:

```sh
claude plugin install pelta --marketplace yulmucoffee/pelta
codex plugin marketplace add yulmucoffee/pelta && codex plugin add pelta@pelta
```

Then say "Install Pelta" to one of them, once: a plugin brings the hooks, and the program is fetched
only when you agree, or by itself [in the cloud](#in-the-cloud). Codex runs a hook only after you
allowed it: type `/hooks` in Codex once.

### In the cloud

Claude Code on the web starts each session on a new, empty computer, so what you install in one is gone in the
next. Add Pelta to your claude.ai account instead, once:

1. Open [claude.ai/customize/plugins](https://claude.ai/customize/plugins), choose **Add**, then **Add marketplace**,
   and enter `yulmucoffee/pelta`.
2. Add **Pelta** from it. Turn on **Sync automatically**, and you have each new version by itself.

From version 0.2.7 on, every session you start after that has Pelta, and so has every thread of a project, whichever
repository it works in. The plugin fetches the program when the session starts, within a second. Your agent
then hears of the open pull requests that change the files it is about to change. What agents learned does not come
along: that computer is gone after the session, so there Pelta asks for no notes, and says so when you want one kept.

## What changes for you

**You change windows and go on.** Claude Code runs out of its limit halfway, and its window stays open. You open
Codex and say "carry on". When it reads or changes a file of that work, it is told:

```text
Pelta: this is part of work that Claude Code left off 10m ago.
goal: Round refunds down to 10
what your person asked it, in their words: Round refunds down to 10, and log each one. Then fix the tests.
then: and say so in the mail they get
the whole conversation, if that leaves something open: /home/kim/.claude/projects/-home-kim-shop/1f0c.jsonl
changed: src/pay.ts (1 not committed)
last check: `npm test` failed
its last words: You've hit your session limit · resets 3pm
```

So it finishes what you asked for and not only what was begun. In [our runs](docs/measurements.md#work-that-was-cut-off)
Haiku 5.5 did all of it in 18 of 18 with Pelta and in none of 18 without. Opus 5.6 often finds the old conversation by
itself: 12 of 12 with Pelta, 10 of 12 without.

**You say a rule once.** You told one agent that refunds are rounded down to 10, because the company
that settles them does it so. It keeps that line. Another agent, next week, is told when it first looks at
the project, with whose word it is and when you said it.

**What went wrong once is known to the next agent.** You told one agent that mails sent at the same time got your
account blocked, and it took its change back. The next one, asked to speed up another mailing, knows before it
begins. In [our runs](docs/measurements.md#a-failure-that-was-reported-once) the same failure came back in 6 of
12 tasks without Pelta, and in none of 12 with it. Claude Code's own memory was off in both, since no other agent
and no teammate has that. When a command failed and then passes, the agent is asked whether the reason was something
the code does not show. If so it keeps one line, and another agent that meets the same error is told. If it fails
that way again all the same, the agent is asked to correct the line. Where you share the project, your teammates'
agents are told as well, with whose word it is.

**Two agents do not undo each other's work.** The second to come to a file hears who is at it and
why, before it changes it.

**What is changed elsewhere does not break what is written here.** One agent gives a function another argument
on its branch while another calls it the old way in a different file. Git merges the two without a word, and the
result fails. The one that calls it is told of the change, by an agent of yours or an open pull request, while it
still works on it.

**It knows the open pull requests from the first minute.** Someone's pull request changes the file your agent is
about to change. Your agent looks at how, makes its change fit, and tells you. Whoever wrote it needs no Pelta,
and there is nothing to set up: it is read through the `gh` you are signed in with. "What do I have to do?" also has
an answer on the first day: what waits for your review, and which of your own pull requests failed a check,
conflicts, or is ready to be merged.

**You give a teammate something to do by saying so.** "Leave this to Jaewoo" is enough. Jaewoo hears of
it in their own agent, says "do what was asked", and you are told when it is begun and when it is done.
When their work stops until you decide something, you are told that too, once. Neither of you opens a board or moves a card.

**Your agent knows what your teammates' agents are at.** Before it changes a file that a teammate changed
first, it is told who, on which branch and why. When you ask for what a teammate has begun already, it asks
you once whether to do it together, and if you do, the screen shows it as one task. Teammates see nothing until you share the project, and
then only [this](#sharing-a-project).

**You need not learn its commands, or see them.** Your agent runs them without asking you each time and leaves
them out of its reply. What Pelta tells you yourself is one line in Korean or English, whichever you write
in: who changes the same file and what for, or what a teammate asked or answered.

**You ask one agent to have another look.** "Have Codex check this" puts it to Codex, which tells you
when you next speak to it. The answer comes back the same way. Pelta starts no agent by itself.

Each of these is said once to a session, only when it bears on what the agent is doing. What was
learned is told whole as long as it is short, since the agent judges best what of it holds. Once it is
more than that, the agent looks through it by words, with `pelta learned --find`. An agent that keeps
a line is shown the nearest of what was kept before, and takes out the one that says the same or no
longer holds. Nothing is added at the start of a session, but for the plugin's one paragraph on when
to use it.

## Ask your agent

| You say | It runs |
| --- | --- |
| "What do I have to do?" | `pelta status all`: first what waits for you in every project (reviews, your own pull requests, requests, answers, work that is blocked or waits for you to merge it, things kept for later), then what goes on there |
| "Who else is changing this file?" | `pelta status <file>`, with how each open pull request changes it |
| "Where were we?" | `pelta status`: the same for the project you are in, with where each piece of work was left |
| "What got done this week?" | `pelta status week`, with what is not in the main branch yet |
| "What is Jaewoo at?" | `pelta status all`, over every project you share |
| "Keep that for later" | `pelta later "<what>"` |
| "The back end is the same project" | `pelta learned --together <folder>`. "The blog is a separate one" is `pelta learned --apart <folder>` |
| "Share this with my teammates" | `pelta share on`, and `pelta share off` to stop |
| "Share everything I work on with Jaewoo" | `pelta share`, which finds those projects, then `pelta share on <folder> <folder>`: one question that names each |
| "Leave this to Jaewoo" | `pelta ask Jaewoo "<what>"` |
| "Do what was asked of me" | `pelta status all`, then `pelta later start <id>` and `pelta answer <id>` |
| "That one is urgent" | the same with `--priority urgent`. What other tasks wait for comes first by itself |
| "Put it on GitHub as an issue" | the same with `--issue new`. Your agent asks you first. The issue is assigned to you when work on it begins, and closed when that work is in the main branch |
| "Show me my GitHub issues there too" | `pelta issues on` |
| "Whoever has time should do this" | `pelta ask team "<what>"`, in a project you share. All see it until someone takes it on |
| "Show me Pelta" | `pelta show`, a page in your browser |
| "Keep the blog off that page" | `pelta settings hide blog`, and `pelta settings show blog` to have it back. `pelta settings` in your terminal lets you choose from a list. What is written down stays the same |
| "Is Pelta working?" | `pelta doctor`: which agents are connected and when each was last heard from, and whether a newer Pelta is out |

![The page: under each project the parts of it that were worked on, with a line for what was done one after another, solid where it was worked on and dotted where it waited, and what is next after now](docs/screen.gif)

The page begins with the last three hours, and goes from one hour to a year. Each part of a project that was worked
on then has one line, and another bends off it only for what was done at the same time. A line is called by the task that
the upright line is on, so the names change as you move it. Time in which nobody worked is folded into a band
that says how long it was. With more tasks in a day than fit, those that are over are one line for each part of the
project, which opens when pressed. From a week on there are only the parts.

Agents name the part they work on. What was done before that is sorted once, when you first open the page, by your
Claude Code with Sonnet: it is given the titles and nothing else. Later it is asked again only when five
or more pieces of work have come that no agent named, and at most once a day. In the same question it is asked for a
short name for what is written on the page in another language than your browser's, or too long to fit: the newest
hundred titles, forty commits of the last day, and the parts. It also says which titles are steps of one job, such as a
version and then its plugin, and those share a line. For what comes later it is asked at most once an hour, while the
page is open.

## What it writes down, and where

Everything is in `~/.pelta`, readable by your account only. None of it leaves this computer unless you share a
project, or have a task put on GitHub, which goes there through the `gh` you are signed in with. The titles that
the page has sorted go to the model of your Claude Code, as what you work on with it does.

That `gh` is also asked which pull requests are open in the project you work in: at most every ten minutes while
an agent works, and when you ask. It is told nothing by that but which repository is meant. How they change
their files is kept in `~/.pelta` until they are over. Anyone can open a pull request in a public repository, so
your agent hears only of those by the project's owners, members and collaborators, by number and name. Of anyone
else's it is told at most that you are asked to review it. While the page is open, that is asked for every project on
it, and how your pull requests and your teammates' stand: reviews, checks, or over. Of yours that are over, it is asked
when they were worked on, so that what was done elsewhere has its line before you fetch it. For a project you share it is also
asked for people's GitHub pictures, which are fetched with `curl` and kept in `~/.pelta/faces`.
`pelta issues off` stops all of it for a project.

Once a day, beside an agent's work, `curl` asks GitHub which version of Pelta is the newest, and sends nothing
with the question. A newer one is spoken of once, when you ask what there is to do.

| | |
| --- | --- |
| A piece of work | Which agent, folder and branch, which files, when, and the goal in the agent's words |
| Where it was left | The last check and whether it passed, the first 300 characters of the agent's last answer, and in which file the agent keeps the conversation |
| A note | One line, the files it is about, and whether you said it or an agent found it out |

What you type is not kept. When another of your agents comes to work that was left off, what you had asked for is
read from the first one's own file of the conversation and told to it. OpenCode has no such file, so there it is
told to ask you. Values from the project's `.env` files, and what looks like a key or a password, are taken out of a
line before it is written or told.

Whether work is finished is read from git: its change is in the main branch, or it is gone. Finished
work is kept for 90 days. A rule you gave stays until you take it out, and what an agent found out goes
once no agent was told of it for 90 days.

## One project in several repositories

Repositories that were changed for one goal count as one project from then on, and so do two of them when
something kept for later in one is begun in the other. Nobody sets that up. The goal is then noted in each,
a rule you gave in one is told where another is changed, once and with the name of the repository it comes
from, and they stand side by side on the page. You can say it yourself, which your agent asks you about once,
and take it back.

Which belong together stays on this computer. It turns no sharing on. Of work that goes through several, a
teammate sees its topic and the files in the repository they share, and not the goal. A line that names
another of your repositories is not sent at all.

## Sharing a project

Say "share this project with my teammates". You are asked once, with what they will see. Everyone who
wants to be seen does the same once. From then on "what is Jaewoo doing?", "leave this to Jaewoo" and
"do what was asked of me" work in your own agent.

With many projects, say it once: "share everything I work on with Jaewoo". Pelta finds the projects others
work in from their commits, and one question names every one of them. A public one is not turned on along
with the rest, and neither is one you said no to before.

The page that "show me Pelta" opens draws their work beside yours, each person in a colour of their own.
A switch on it leaves only yours.

There is no server. What you share goes through the repository that you already share, where each person
has one small file of their own outside the branches: `refs/pelta/state/<a random name>`. It starts no
checks, is not in anyone's clone, and is replaced each time, so the repository does not grow.

| Teammates see | They never see |
| --- | --- |
| The name in your git settings, which agent works on which branch, and since when | What you type |
| What the change is for, in your agent's words, from when you began to share. Only its topic, where it goes through other repositories too | What the agent answers you |
| The names of the files that are changed | What is in them |
| What you ask, answer or hand over, and whether you saw what they asked | Errors, and other projects |
| What your agents keep as learned, from the day this came to your computer or you began to share, whichever is later | What was kept before that |

- What an agent found out and a teammate's agent took out goes from everyone's. A rule that a person
  gave is taken out only where that person works.
- Whoever can read the repository can read it. For a public one that is everyone, so Pelta refuses
  until you say that you want that.
- Whoever can write to the repository could write there under any name. So what comes from there is
  never treated as an instruction: your agent hears that something came, and does it once you say so.
- Your agent gives a teammate something to do without a permission prompt only if you wrote the
  teammate's name as it is in their git settings. Otherwise the agent's own prompt shows first.
- Codex and Grok may keep a command from writing outside the project, so there Pelta's hook sends such a
  request itself. A rule of yours that refuses the command afterwards does not hold it back.
- "Stop sharing" takes yours down. Someone may have read it before.

A teammate without Pelta need not be told of it. When you begin to share, you are asked whether their agent should
offer it: say yes and commit the change you are shown. The first time they work in the project, their agent does what
they asked, then asks whether to install Pelta. It asks once, whatever they answer. Sonnet and Opus did so in each of
our runs, while Haiku mostly left it out. For that `pelta share notes` adds
a few lines to `AGENTS.md`, and to `CLAUDE.md` if there is one, and `PELTA.md` for what the team decided.

## For agents

```console
$ pelta goal "Round refunds down to 10" --topic payments
noted: Round refunds down to 10

$ pelta learned --rule "Refunds are rounded down to 10, the settlement company does it so"
kept as 59a23c. Your person's agents are told when it bears on what they do. `pelta learned drop 59a23c` takes it out

$ pelta ask codex "Check the refund rounding, reproduce what you find"
asked, as b08b90. Codex is told when your person next speaks to it, so do not wait for it
```

`pelta --help` lists the rest. Every error ends with a `next:` line that names what to run.

| Agent | Connected through | Tried |
| --- | --- | --- |
| Claude Code | a plugin, or its hooks | Yes, with real sessions: [measurements](docs/measurements.md#three-real-sessions) |
| Codex | a plugin, or its hooks | Yes, signed in on a Mac, carrying on from Claude Code: [measurements](docs/measurements.md#codex) |
| Grok | its hooks | Yes, signed in on a Mac, carrying on from Claude Code: [measurements](docs/measurements.md#grok) |
| OpenCode 1 | a plugin file that `pelta init` writes | With a stand-in for the model, on Linux: [measurements](docs/measurements.md#opencode) |

A model you serve yourself, or any other that is not the agent's own, goes by its name: `Claude Code
(qwen3-coder:30b)` in what your agents and you read, and a line of its own under "Agents" on the screen. There
is nothing to set up. Teammates see the agent only. A program that starts one of these agents for you, with
your own settings, needs no connection of its own.

An agent that has no hooks can still run the commands. `pelta init AGENTS.md` adds a few lines to the
project's `AGENTS.md` that tell it when. It then looks for itself: it is not told in the moment it
changes a file. Everyone who has the repository gets these lines.

## What it costs

| | |
| --- | --- |
| Added to each change and each command | About 1 ms of Pelta's own work at most, on top of starting a process |
| Added to what the agent reads | Nothing at the start, or about 100 tokens with the plugin. A few lines when there is something to say. |
| Running in the background | Nothing. After a change a second process asks git what became of it, and ends. No agent waits for it. |

How these were measured, and on what: [docs/measurements.md](docs/measurements.md).

## Installing, for agents

If your person asked you to install Pelta, set it up or apply it to their project, this is all of it. There is
no need to read the code first. In a session in the cloud, where `CLAUDE_CODE_REMOTE` is `true`, install nothing:
it would be gone with the session. Give your person the two steps under [In the cloud](#in-the-cloud). Anywhere else:

1. In the project they work in, run `curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh`.
   It checks the download against its checksum, puts `pelta` in `~/.local/bin`, and connects the
   agents that are on this computer.
2. If `pelta` is not found afterwards, this shell started before the install: use `~/.local/bin/pelta`.
   If the plugin `pelta` is already in this agent, its skill says how to do this instead.
3. If the installer printed a `next:` line, or your person asked to share the project, run
   `~/.local/bin/pelta share on`, in a command of its own. That is how your person is asked: it shows them what
   others would see, and shares nothing unless they say yes. If it says that they were not asked, ask them what
   it prints.
4. Tell your person in two or three lines that it is there, that they can work as they always do, and what the
   installer printed that is theirs to do, such as `/hooks` in Codex.

To remove it: `pelta init --remove`, then delete `~/.local/bin/pelta` and `~/.pelta`.

## Build from source

```sh
cargo install --git https://github.com/yulmucoffee/pelta pelta-cli
```

## License

[MIT](LICENSE). Contributions need no CLA. Pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

The screen shows each agent's logo so you can tell them apart. Those logos are trademarks of the companies that make the agents. Pelta is not affiliated with them or endorsed by them.
