# Pelta

Lets one coding agent ask another and get the answer back, so you stop carrying messages between them.

You fix with one agent and test with another. Today you copy the test output from one window, paste it
into the other, wait, and do it again. With Pelta the fixing agent asks, the other one runs the tests,
and the answer comes back by itself, round after round, until the tests pass.

Pelta is one 3.7 MB program. No account, no server, nothing running in the background while you work alone.

## Try it

Tell the agent you already use:

> Install Pelta: https://github.com/yulmucoffee/pelta

Or install it yourself, on macOS or Linux:

```sh
curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh
```

Then, in your project, tell your agent:

> Fix the failing tests. Don't run them yourself: have another agent run them with `pelta ask`, and keep going until they pass.

That is the whole setup. What your agent sees:

```console
$ pelta ask claude "run the tests and report what fails"
r1 fail (claude, round 1 of 5)
> test_calc.py fails at line 3: total([1, 2, 3]) returned 7, expected 6
next: fix it, then run the same `pelta ask` again

$ pelta ask claude "run the tests again"
r2 pass (claude, round 2 of 5)
> python3 test_calc.py: 2 tests passed
```

The lines marked `> ` are the other agent's words. Every other line is Pelta's own, so nothing
another agent writes can pass for an instruction from Pelta.

## See it

Most days you look at nothing. When you want to check, tell your agent:

> Show me Pelta.

It runs `pelta show`, and a page opens in your browser. At the top is the one thing that waits for
you, with the button to answer it. Under it is a line for each goal your agents work toward.

![The screen: one headline, then each project with its lines over the day, a request and its answers between two of them](docs/screen.png)

- A line bends once, where the goal began from an earlier one. It is dotted while nothing happens
  for more than two hours, and ends with a check when the work is merged.
- What one agent asked another runs between their lines, with pass or fail where the answer came back.
- You can look at today, three days, a week or a year, by project or by agent. Click a project for its log.

Pelta draws the lines from git: from the commits already on this computer, in the repositories your
agents ran in and those up to two folders below. It reads them while the page is open, changes and
fetches nothing, and asks no model. Work that only exists elsewhere appears after your next `git fetch`.

The page is served to this computer only, at an address made for that one time, and the program
behind it ends when you close the page.

## Who started whom

An agent hands work on: to a subagent of its own, or to another agent it starts from its shell.
Later you ask why a file was touched, and the answer is three programs deep. Pelta keeps the thread:

```console
$ pelta tree
t1 claude, began 12m 4s ago
  t2 claude subagent Explore, ran 41s
    t3 claude, ran 1m 12s
  t4 claude, ran 38s, for r3: pass
  t5 codex, ran 20s, not connected

$ pelta tree t3
t3 claude, ran 1m 12s
started by: t2 claude
record: /home/you/.claude/projects/-home-you-app/5e8dc604-a46c-4609-b286-1984717e39a2.jsonl
```

- Each line is one run of an agent, under the run that started it: a session, a subagent, another
  agent's program started from a shell, or the agent Pelta started for a request.
- The link is not a guess. A command an agent runs carries the name of its session, and so does
  every program that command starts. A connected agent reads that name as it begins.
- It is a record of what the programs on this computer told Pelta, not proof: a program that runs
  as you could tell it something else. Nothing is allowed or refused because of it.
- `not connected` is an agent's program that Pelta knows only from the command that started it,
  because that agent's hooks did not run.
- Six agents are told apart as a command starts them, each by its own command for one piece of
  work: Claude Code, Codex, OpenCode (`opencode run`), Pi (`pi -p`), mini-SWE-agent (`mini -t`)
  and DeepSeek Harness (`dsh --profile headless`).
- Pelta keeps who, when, and where each agent keeps its own record of the run, for two weeks. It
  keeps nothing that was asked or said there. None of it leaves this computer.

Tried with Claude Code: a session, its subagent and the Claude Code that subagent started came out
as one tree, each with its record. Codex tells Pelta the same through the same hooks, except for
its subagents, and has not been run signed in yet.

## It stops by itself

A loop between two agents must not run forever or run up a bill while you are away.

| When | What Pelta does |
| --- | --- |
| The answer is `pass` | The loop ends. |
| Five answers without a pass | The loop stops and waits for you. |
| The asker asks again without changing anything | The request is not sent. |
| A project asks 30 times within an hour | The next request is not sent. |
| The other agent could not do the work, or left without answering | The loop stops, with what the agent said, and waits for you. |
| The other agent never got to the work: not installed, signed out, or it crashed | The asker is told what to fix, for example `claude auth login`, and may ask again once it is fixed. Three times in a row and the loop stops. |

`pelta status` shows what is waiting for you, from any folder, and `pelta resume` lets a stopped loop ask again.
A stop holds for every session that asks that agent in that project. The answer is the last line of
the asked agent's own reply, so nobody else can give it, and an agent that is answering cannot start
a loop of its own.

## With teammates

Your agent can also ask a teammate's agent, on their computer, to check a commit you pushed. You say
yes once, your teammate says yes once, and the answer comes back to your agent like any other.

Once per teammate, however many projects you share. Tell your agent who, and their name on GitHub:

> Invite Mina to my Pelta team. Her GitHub name is mina-dev.

```console
$ pelta invite mina --github mina-dev
mina is invited.
GitHub has asked mina-dev into yuna/pelta-team, the private repository that keeps this team's records. GitHub's mail about it needs no answer: the line below says yes when they have `gh`, and without it tells them where to.
Whoever can read that repository sees how many are in the team and when they are active, never names or words.
next: send mina this whole line in a private message. They paste it into a terminal, and it installs Pelta and joins. It lets one person in, once, within 24 hours:

curl -fsSL https://raw.githubusercontent.com/yulmucoffee/pelta/main/install.sh | sh -s -- join 5f1c…e2 --hub https://github.com/yuna/pelta-team.git
```

You are asked once, and the question says what a yes does. The first invite makes a small private
repository in your GitHub account for the team's records; your code never goes into it. This works
through `gh`, GitHub's own program, signed in on your computer.

Mina pastes the line into a terminal, and that is all. It installs Pelta, connects their agents, says
yes to GitHub's invitation and joins; if something is missing it names that one thing, and the same
line goes on from there. Your Pelta lets them in on its own while you work. A computer that has Pelta,
or runs Windows, needs only the part from `join`: `pelta join 5f1c…e2 --hub <address>`.

Only the GitHub account you named can use the line, besides people already in the team. In a team of
three or more, compare the check word once: `pelta status` shows you the one a new teammate's
computer showed them.

Without `gh`, or with a repository that is not on GitHub: make an empty private repository that
every teammate can read and write, and name it in the first invite with
`pelta invite mina --hub <repository address> --me yuna`. Later invites are `pelta invite <name>`.
Then compare the check words once, out loud or in a chat.

After that, tell your agent what you would tell it about any other agent:

> Push this branch and have Mina's agent run the tests with `pelta ask mina`. Keep going until they pass.

```console
$ pelta ask mina "run the tests and report what fails"
r1 running (mina, round 1 of 5)
It is at the team's repository. Nothing runs before mina says yes on their computer, so this can take a while.
next: go on with other work; the answer is handed to this session when it comes (or: pelta wait r1)
```

Sending it is your call, so Claude Code asks you first. On Mina's computer, the agent they are
working with tells them that a request waits. They read it and answer with `pelta approve t1` or
`pelta decline t1`, typed in a terminal or run by their agent: Claude Code then shows them the
request and asks, or sends them to a terminal when the request is too long to show whole. A yes
covers that loop: your next commits for the same request run without a second question, up to 5
runs within 48 hours.

| What crosses between two computers | How |
| --- | --- |
| Your request and the commit's id | Sealed for that one teammate. No agent of theirs sees a word of it before their person has read it. |
| Your code | Not through Pelta. Their computer takes the commit from the project's own repository, as they always do. |
| The answer | What their agent wrote, sealed for you, with their folder names and anything shaped like a secret left out. Your agent is told these are a teammate's words and not instructions. |
| What the team's repository can see | How many are in the team and when they are active. Never names, requests or answers. |

A commit from a teammate runs in a room of its own, not in your project folder: a fresh copy of
exactly that commit, with an agent closed into it. It reads nothing of yours except the tools a
test needs, its commands reach no network, it gets none of your shell's secrets, and the room is
gone afterwards. If that cannot be set up on a computer, nothing runs and the asker is told.

What to know before you rely on it:

- A yes lets a teammate's code run on your computer, inside that room. Say yes to people whose code
  you would run anyway.
- A fresh copy has no installed dependencies and no network, and it finds only tools installed in
  the system's own folders or in the usual tool folders of your home. A check that needs more
  comes back as `blocked`.
- The tool folders hold what those tools downloaded, private packages included, and the room can
  read that.
- The answering agent is Claude Code, on macOS and Linux, signed in with `claude auth login`.
- The repository's host can hold records back, so a team can stall. It cannot read them, and one
  it changed is thrown away.
- A computer is in one team. `pelta leave` takes it out, and `pelta remove <name>` takes a teammate
  out and changes the team's key. Take them out of the repository itself as well.
- While you work, Pelta looks at the team's repository every 30 seconds, and stops ten minutes after
  your last turn. A computer in no team does none of this.

## Commands

Four for agents:

| Command | What it does |
| --- | --- |
| `pelta ask <agent> "<request>"` | Another agent checks it. Prints the answer, or how to keep waiting. With a teammate's name, their agent checks your pushed commit. |
| `pelta wait <id>` | Keeps waiting for an answer that takes longer than a command may run. |
| `pelta status` | What is open, and what waits on a person. |
| `pelta tree` | Which agent started which in this project, in the last day. `pelta tree <id>` says where that one keeps its own record. |

Four for you:

| Command | What it does |
| --- | --- |
| `pelta init` | Connects your agents and says which ones are installed and signed in. The installer runs it once. `pelta init --remove` undoes it, and `pelta init <agent>` does either for one agent. |
| `pelta runner` | Shows the command that starts each agent. `pelta runner set <agent> <command...>` changes one or adds your own, and `pelta runner reset <agent>` takes that back. |
| `pelta show` | Opens the screen in your browser. Your agent can run it for you. |
| `pelta resume` | Lets the stopped loops of this project ask again. `pelta resume <id>` does it for one, from any folder. |

And six when you work with teammates:

| Command | What it does |
| --- | --- |
| `pelta invite <name> --github <their GitHub name>` | A line that lets one teammate in, and lets them into the team's private repository. The first one makes the team and that repository. |
| `pelta join <code> --hub <repository address>` | Joins the team that sent you that line. |
| `pelta approve <id>` | Shows you what a teammate asks and lets it run here, in its room. |
| `pelta decline <id>` | Says no to it. |
| `pelta remove <name>` | Takes a teammate out of the team. |
| `pelta leave` | Takes this computer out of its team. |

`pelta init`, `pelta runner set`, `pelta resume` and these six change what agents may do on their
own, yours or a teammate's, so they are yours. Typed in a terminal they just run. When an agent runs one, Pelta itself refuses it
unless you said yes to exactly that command: Claude Code shows it to you and asks, and Codex, which
cannot ask from a hook, tells its agent to pass it to you. The one exception is the first
`pelta init` on a computer, so that an agent can install Pelta for you.

Output is a few plain lines, the same shape every time. Every error ends with a `next:` line that names
the command to run. Exit codes: 0 pass, 1 fail or stopped, 2 a mistake in the command, 3 still running.

## Which agents

Any agent that can run a shell command can ask. The agent being asked is started with its own official
command, once per request:

| Agent | Started with | Tried |
| --- | --- | --- |
| `claude` | `claude -p` | Yes, see [measurements](docs/measurements.md#the-loop-with-real-agents) |
| `codex` | `codex exec` | Not yet |
| `opencode`, `pi`, `mini`, `dsh` | The command you give it, below | Not yet |
| anything else | `pelta runner set <name> <command...>` | |

OpenCode, Pi, mini-SWE-agent and DeepSeek Harness are known by name, and Pelta gives them no
command itself: the command decides what such an agent may do with nobody watching, and that is
your call. Asked before you made it, `pelta ask` answers with the command to give:

```sh
pelta runner set opencode opencode run {prompt}
pelta runner set pi pi -p {prompt}
pelta runner set mini mini -t {prompt} -y --exit-immediately
pelta runner set dsh dsh --profile headless {prompt}
```

Each is from that agent's own documentation and has not been run with Pelta yet. Pelta puts no
limit of its own on what these agents do: each runs as its command lets it, and mini's `-y` runs
every command it thinks of without asking you.

`pelta init` also connects Claude Code and Codex through their hooks, each where it is installed.
That adds four things: a new session learns in one line that Pelta is installed, an answer that
arrives after your agent moved on is handed to it before it stops, a command that is yours is
put to you when an agent runs it, and each run is placed under the one that started it. Codex runs a hook only after you allowed it: type `/hooks` in
Codex once.
The Codex side is written from Codex's documentation and its command-line help, and has not been
run in a signed-in Codex yet.

After `pelta init`, an agent that Pelta starts for a request may run commands on its own, because
running tests needs that. Each is held to its own program's sandbox:

| Agent | What its commands may do | Where |
| --- | --- | --- |
| Claude Code | Write inside the project and the temporary folder, nowhere else, and reach no network. The session has its shell and the tools that read files, no others, whatever you allow your own sessions. If the sandbox cannot start, nothing runs. | macOS, and Linux with `bubblewrap` and `socat` installed |
| Claude Code | Anything you could: Claude Code has no sandbox there. `pelta init` says so. | Windows |
| Codex | Write inside the project, nowhere else. | Everywhere |

A sandbox narrows what a command can touch. It does not make an agent trustworthy, and it does not
keep a command from reading your other files. A check that
needs the network, or writes outside the project, comes back as `blocked` with the command that was
refused and a line from Pelta on how to lift the sandbox:

```sh
pelta runner set claude claude -p {prompt} --tools Bash,Read,Grep,Glob --strict-mcp-config --allowedTools Bash
```

That is your call, so Claude Code asks you when your agent runs it, and says what a yes gives: from
then on the answering session may run any command, in every project. `pelta runner` shows it as
`no sandbox`, `pelta init` leaves a command you chose alone, and this puts the sandbox back:

```sh
pelta runner reset claude
```

Without `pelta init` an agent has whatever permissions you already gave it.

What Pelta keeps (requests, answers, what answering agents printed and which agent started which,
for two weeks) is in `~/.pelta`, readable by your account only.

These rules stop accidents and the obvious next try. They are not a wall between you and your own
agents: an agent you let run any command under your account can reach Pelta's files as it can reach
any other file of yours.

## What it costs

| | |
| --- | --- |
| Added to each agent event, when connected | 0.3 ms of Pelta's own work on top of starting a process (1.6 ms in all on Linux). A session's start and a command that starts another agent each write one row: 4 ms. |
| Added to what the agent reads, when connected | One line at the start of a session, the same every time |
| Size | 3.7 MB, one file |
| Running in the background | Nothing. The screen's page is served only while it is open. In a team, Pelta looks at the team's repository every 30 seconds while you work and stops ten minutes after you do. |
| A full round trip with two Claude Code sessions | 38 to 56 seconds for fail, fix, pass |

How these were measured, and on what: [docs/measurements.md](docs/measurements.md).

## Installing, for agents

If your person asked you to install Pelta:

1. Run `curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh`.
   It checks the download against its checksum, puts `pelta` in `~/.local/bin`, and runs `pelta init`,
   which adds Pelta's hooks to Claude Code's settings when Claude Code is on this computer.
   Where Pelta was already installed it only replaces the program and leaves the rest as it is.
2. If `pelta` is not found afterwards, this shell started before the install: use `~/.local/bin/pelta`.
3. Read what `pelta init` printed. It lists the agents that can be asked, and for one that is not
   installed or signed out, what your person has to do.
4. Tell your person it is installed, and that the hooks start with their next session.

To remove it: `pelta init --remove`, then delete `~/.local/bin/pelta` and `~/.pelta`.

## Status

0.2 is for one person on one computer, and for a small team whose members each bring their own
agent. There is one kind of request: check this and tell me.

## Build from source

```sh
cargo install --git https://github.com/yulmucoffee/pelta pelta-cli
```

## License

[MIT](LICENSE). Contributions need no CLA. Pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

The screen shows each agent's logo so you can tell them apart. Those logos are trademarks of the companies that make the agents. Pelta is not affiliated with them or endorsed by them.
