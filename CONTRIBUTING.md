# Contributing to Pelta

Pull requests are welcome from anyone. There is no contributor agreement to sign.

Pelta is small on purpose, and every change is held to three things: it stays light, it does not
break, and an agent can use it without being taught. [AGENTS.md](AGENTS.md) says how code here is
written. It applies to people as much as to agents.

## A bug

Open an issue with the bug form: what you ran, what came back, and what you expected instead. If you
have the fix, send it.

A security problem goes through "Report a vulnerability" on the repository's Security tab, not into
an issue.

## A fix, or a new agent Pelta can ask

Send the pull request. These are the changes that are easiest to take.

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

Pelta is under [Apache 2.0](LICENSE). You keep the copyright in what you write, and sending it here
puts it under the same licence.
