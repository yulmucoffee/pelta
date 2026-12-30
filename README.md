# Pelta

See what everyone in a project is working on, from the coding agent you already use.

You and a teammate each work with an agent of your own. You find out that you both changed the same
file when the merge fails, and what the other is on by asking in a chat. With Pelta your agent knows:
it tells you before the two of you clash, answers "how far is Jaewoo?", and passes a request along
when you say so.

Pelta is one 1.3 MB program. No account, no server, no invitation. It goes through the Git repository
you already share, and you keep using Claude Code or Codex as they are.

## Try it

Tell the agent you already use:

> Install Pelta: https://github.com/yulmucoffee/pelta

Or install it yourself. In Claude Code, on macOS or Linux, it is a plugin:

```
/plugin install pelta --marketplace yulmucoffee/pelta
```

From a shell that is `claude plugin install pelta --marketplace yulmucoffee/pelta`. The plugin fetches
the program from this repository's releases, checks it, and puts it in `~/.local/bin`. You turn it off,
update it and remove it in `/plugin`.

For Codex, or both at once:

```sh
curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh
```

Then, in a project, start a new session and say:

> Share this project with Pelta.

Everyone who works in that repository does the same once. That is the whole setup.

## What you say

| You say | What happens |
| --- | --- |
| "How far is Jaewoo?" | Your agent tells you what Jaewoo's agents work on, on which branch, and how long ago that was. |
| "What is in my inbox?", "What do I have to do?" | Requests from others, answers to yours, and what you left unfinished. |
| "Ask Jaewoo to check the payment test on a Mac." | Jaewoo sees it in their own agent the next time they type something. |
| "Do what they asked." | Your agent does it here, in this conversation, with your settings. The result goes back when it is done. |
| Nothing | Before your agent changes a file that a teammate also changed, both of you hear of it. Once, in one line, and nothing is held back. |

Nobody's agent is ever started by someone else. A request is a few words, and it stays that until the
person it was sent to says to do it.

## What the others see

Sharing is off until you turn it on, for each project by itself. Then everyone who can read the
repository can see:

- your name, as Git has it, and which agent works
- the branch, and the files changed there that are not in the main branch yet
- what the change is for, in a line your agent writes
- when, and what you ask of each other

They never see what you type, what the agent answers or what is in the files. Before a line leaves,
Pelta takes out what looks like a key, a password, an email address or a folder on your computer, and
what looks like one in the project's own `.env` files. That catches the usual forms, not every secret there can be.

In a public repository that would be everyone, so Pelta refuses there until you say you want it.
`pelta sync off` stops it and takes down what was shared.

## In the repository

What is worth keeping belongs to the project, not to one computer. If you want, `pelta sync notes`
adds two things for you to commit:

- `PELTA.md`, one file for what was decided and learned here. Agents look there when it bears on
  their work. It is never pushed into a conversation.
- Four lines at the end of `AGENTS.md` that say so, for any agent, with Pelta or without. They go into
  `CLAUDE.md` as well where Claude Code would read only that.

What was already written there stays as it is.

## How it works

Each person has one Git ref of their own in the shared repository, `refs/pelta/state/<id>`, which
holds one small JSON file. It is not a branch or a tag, so it is in nobody's branch list and an
ordinary clone or fetch does not bring it. Nobody writes to another's, so nothing has to be merged.
Your own clone gets no ref, no commit and no setting from Pelta.

Your agent's hooks note what it changes, and a process of its own sends that on and reads what is
new. No hook waits for the network: without one, you see what was read last and how old it is.

Which files count as changed is Git's word: what is not committed, and what is committed but still
different from the main branch. A change made from a shell counts, and work that was merged is over
without anyone saying so.

Whoever can write to the repository can also write to these refs, without the review your code goes
through. So a name is what someone calls themselves, not proof. Pelta puts your own state back if
someone changes it, and marks a known name that comes from a new computer.

A request reaches your agent only when you ask to see it. Until then it is told that there is one, and
you see the words. Once you say to do it, your agent works under the permissions of that session. If
you have turned every question off there, only Pelta's words tell it not to follow a request too far.

## See it

> Show me Pelta.

It runs `pelta show`, and a page opens in your browser: what waits for you at the top, and under it a
line for each goal in your projects. Pelta draws the lines from git, from the commits already on this
computer, in the repositories your agents ran in and those up to two folders below. It reads them
while the page is open, changes nothing, and asks no model.

The page is served to this computer only, at an address made for that one time, and the program
behind it ends when you close the page.

## Commands

You do not have to learn these. Your agent does, from `pelta --help`.

| Command | What it does |
| --- | --- |
| `pelta inbox` | What waits for you, in every project you share. |
| `pelta ask "<name>" "<what>"` | Asks a teammate for something. |
| `pelta answer <id> "<result>"` | Says what came of a request, or takes your own back. |
| `pelta status` | Who is working on what here. `pelta status all` says it for every project. |
| `pelta sync "<goal>"` | Says what a change is for. `--blocked "<on what>"` adds what holds it up. |
| `pelta sync` | Sends and reads now, not at the next turn. |
| `pelta sync on`, `pelta sync off` | Shares this project, or stops. |
| `pelta sync notes` | Adds the shared notes to the repository. |
| `pelta show` | Opens the screen in your browser. |
| `pelta init` | Connects your agents that have no plugin of Pelta's. The installer runs it once. `pelta init --remove` undoes it. |

In Claude Code these run without a question, except for `pelta sync on` and what changes your files or
settings. Those are yours to decide, and Claude Code asks you. However sharing was turned on, the next
time you type something you see a line that it is on, and how to turn it off.

Output is a few plain lines, the same shape every time. What others wrote starts with `> `, on one
line, so none of it can pass for a word of Pelta's. Every error ends with a `next:` line that names the command
to run. Exit codes: 0 done, 1 done here but not in the repository yet, 2 a mistake in the command.

## Which agents

| Agent | Connected through | Tried |
| --- | --- | --- |
| Claude Code | A plugin, or its hooks | Two people on one Linux computer, each with a signed-in session: sharing, asking, the inbox, answering, one file changed by both. Two computers are next. |
| Codex | Its hooks. Type `/hooks` in Codex once to allow them. | With made-up events in Pelta's own tests. Codex cannot put a command to you from a hook, so it asks by its own rules. |
| Any other that can run a command | `pelta sync "<goal>"` as it begins a change | Not yet |

People who use different agents see each other all the same.

## What it costs

| | |
| --- | --- |
| Added to each change an agent makes | 0.8 ms of Pelta's own work on top of starting a process (2.1 ms in all on Linux), and 0.7 ms more through the plugin. |
| Added to what the agent reads | Three lines at the start of a session, or two and a skill of about 100 tokens with the plugin, and what is new from others, once. |
| Size | 1.3 MB, one file |
| Running in the background | A process for a second or two, at most once a minute while your agent works in a shared project. |

How these were measured, and on what: [docs/measurements.md](docs/measurements.md).

What Pelta keeps on your computer is in `~/.pelta`, readable by your account only: what each session
changed and the first line of what you typed, for two weeks.

## Installing, for agents

If your person asked you to install Pelta:

1. Run `curl -fsSL https://github.com/yulmucoffee/pelta/releases/latest/download/install.sh | sh`.
   It checks the download against its checksum, puts `pelta` in `~/.local/bin`, and runs `pelta init`,
   which adds Pelta's hooks to the settings of Claude Code and Codex where they are on this computer.
   Where Pelta was already installed it replaces the program and renews the hooks that are there.
2. If `pelta` is not found afterwards, this shell started before the install: use `~/.local/bin/pelta`.
3. Tell your person it is installed, that it starts with their next session, and that "Share this
   project with Pelta" turns it on for a project. Do not turn it on for them.

To remove it: `pelta sync off` in each project you share, `pelta init --remove`, then delete
`~/.local/bin/pelta` and `~/.pelta`.

## From 0.2.2 or earlier

Pelta used to have one agent ask another to run something, and that is gone: `pelta ask` now asks a
person. `pelta wait`, `resume`, `runner` and `tree` are gone with it. What they kept (`pelta.db` and
`runs` in `~/.pelta`) is no longer read, and can be deleted.

## Build from source

```sh
cargo install --git https://github.com/yulmucoffee/pelta pelta-cli
```

## License

[MIT](LICENSE). Contributions need no CLA. Pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).

The screen shows each agent's logo so you can tell them apart. Those logos are trademarks of the companies that make the agents. Pelta is not affiliated with them or endorsed by them.
