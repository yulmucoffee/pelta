# Contributing to Pelta

Pull requests are welcome from anyone. There is no contributor agreement to sign.

Pelta is small on purpose, and every change is held to three things: it stays light, it does not
break, and an agent can use it without being taught. [AGENTS.md](AGENTS.md) says how code here is
written. It applies to people as much as to agents.

## What is taken first

1. Fixes for bugs.
2. Working on another operating system, or working better on one.
3. Security.
4. Speed and not breaking.
5. New features.

## A bug

Open an issue with the bug form: what you ran, what came back, and what you expected instead. If you
have the fix, send it.

A security problem goes through "Report a vulnerability" on the repository's Security tab, not into
an issue.

## A new agent

Pelta itself stays small, so an agent is connected from outside it wherever that works.

Asking a new agent needs no change to Pelta. Any program that takes the request as an argument and
can run a shell command will do:

```sh
pelta runner set <name> <command...>
pelta ask <name> "run the tests and report what fails"
```

An agent can ask as soon as it can run `pelta ask`. If you got one working this way, a pull request
that adds it to the table in the README, with what you ran, helps the next person.

Change Pelta for an agent only when this was not enough, and say in the pull request what was
missing. Today that is the case for what Pelta does through Claude Code's hooks and for no other
agent yet: handing over an answer that arrives after the agent has moved on, and putting setup
commands to the person before an agent runs them.

## A new feature

Open an issue first and say what you want it to do. Nothing requires it, but a feature that makes
Pelta heavier or gives agents more to learn may not be taken however well it is written, and it is
better to find that out before the work than after.

## Before you open a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

One change in one pull request, with what you checked and what you did not.

## Licence

Pelta is under the [MIT licence](LICENSE). You keep the copyright in what you write, and sending it here
puts it under the same licence.
