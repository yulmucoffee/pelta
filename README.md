# Pelta

Lets one coding agent ask another and get the answer back, so you stop carrying messages between them.

You fix with one agent and test with another. Today you copy the test output from one window, paste it
into the other, wait, and do it again. With Pelta the fixing agent asks, the other one runs the tests,
and the answer comes back by itself, round after round, until the tests pass.

Pelta is one 2.5 MB program. No account, no server, nothing running in the background.

## Try it

Install on macOS or Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/yulmucoffee/pelta/main/install.sh | sh
```

Then, in your project, tell your agent:

> Fix the failing tests. Don't run them yourself: have another agent run them with `pelta ask`, and keep going until they pass.

That is the whole setup. What your agent sees:

```console
$ pelta ask claude "run the tests and report what fails"
r1 fail (claude, round 1 of 5)
test_calc.py fails at line 3: total([1, 2, 3]) returned 7, expected 6
next: fix it, then run the same `pelta ask` again

$ pelta ask claude "run the tests again"
r2 pass (claude, round 2 of 5)
python3 test_calc.py: 2 tests passed
```

## It stops by itself

A loop between two agents must not run forever or run up a bill while you are away.

| When | What Pelta does |
| --- | --- |
| The answer is `pass` | The loop ends. |
| Five answers without a pass | The loop stops and waits for you. |
| The asker asks again without changing anything | The request is not sent. |
| The other agent could not do the work, or left without answering | The loop stops, with what the agent said, and waits for you. |
| The other agent never got to the work: not installed, signed out, or it crashed | The asker is told what to fix, for example `claude auth login`, and may ask again once it is fixed. Three times in a row and the loop stops. |

`pelta status` shows what is waiting for you, from any folder, and `pelta resume` lets a stopped loop ask again.
An agent cannot answer its own request, and one that is answering cannot start a loop of its own.

## Commands

Four for agents:

| Command | What it does |
| --- | --- |
| `pelta ask <agent> "<request>"` | Another agent checks it. Prints the answer, or how to keep waiting. |
| `pelta wait <id>` | Keeps waiting for an answer that takes longer than a command may run. |
| `pelta answer --pass\|--fail\|--blocked "<result>"` | The reply, from the agent that was asked. |
| `pelta status` | What is open, and what waits on a person. |

Three for you:

| Command | What it does |
| --- | --- |
| `pelta init` | Connects your agents and says which ones are installed and signed in. The installer runs it once. `pelta init --remove` undoes it. |
| `pelta runner` | Shows the command that starts each agent. `pelta runner set <agent> <command...>` changes one or adds your own. |
| `pelta resume` | Lets the stopped loops of this project ask again. `pelta resume <id>` does it for one, from any folder. |

Output is a few plain lines, the same shape every time. Every error ends with a `next:` line that names
the command to run. Exit codes: 0 pass, 1 fail or stopped, 2 a mistake in the command, 3 still running.

## Which agents

Any agent that can run a shell command can ask. The agent being asked is started with its own official
command, once per request:

| Agent | Started with | Tried |
| --- | --- | --- |
| `claude` | `claude -p` | Yes, see [measurements](docs/measurements.md#the-loop-with-real-agents) |
| `codex` | `codex exec` | Not yet |
| anything else | `pelta runner set <name> <command...>` | |

`pelta init` also connects Claude Code through its hooks. That adds two things: an answer that arrives
after your agent moved on is handed to it before it stops, and `pelta init`, `pelta runner set` and
`pelta resume` are put to you for confirmation when an agent tries to run them.

After `pelta init`, an agent that Pelta starts for a request may run commands on its own, because
running tests needs that, but may not edit files. Without `pelta init` it has whatever permissions
you already gave that agent.

## What it costs

| | |
| --- | --- |
| Added to each agent event, when connected | 0.3 ms of Pelta's own work on top of starting a process (1.5 ms in all on Linux) |
| Size | 2.5 MB, one file |
| Running in the background | Nothing |
| A full round trip with two Claude Code sessions | About 30 seconds for fail, fix, pass |

How these were measured, and on what: [docs/measurements.md](docs/measurements.md).

## Status

0.1 is for one person on one computer, and one kind of request: check this and tell me. Sharing with
other people and other computers comes next.

## Build from source

```sh
cargo install --git https://github.com/yulmucoffee/pelta pelta-cli
```

## License

[Apache 2.0](LICENSE). Contributions need no CLA. Pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).
