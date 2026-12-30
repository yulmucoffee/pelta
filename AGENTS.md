# Working on Pelta

Pelta is judged on three things: it is light, it does not break, and an agent can use it without being taught. Every change is held to them.

## Code

- Names and structure carry the meaning. A comment says why, never what. No commented-out code.
- Write everything here from scratch. Do not copy code from other projects.
- Every dependency costs size, build time and trust. Add one only when the PR says why nothing smaller works. `cargo deny check` must pass.
- A hook never fails the agent's turn, prints nothing when it has nothing to say, and never waits for another computer. What needs one runs in a process of its own.
- `core/` holds what is recorded, how it is shared and what is told of it, and names no agent program. What differs from one agent to the next is one file in `agents/`. `screen/` is the page and its server.
- `plugin/` connects an agent and does nothing else: hooks, a skill, and a launcher that finds or
  fetches the program. What Pelta does and says stays in the program, so every agent gets the same.

## What agents read

- Few commands, short output, the same shape every time.
- What another person wrote is always marked `> `, cut to one line, and never said to be an instruction.
- What leaves this computer is only what `core/state.rs` names. No conversation, no path outside the project, nothing that looks like a secret.
- Every error ends with a `next:` line naming what to run.
- Tests compare the exact text. Changing a word an agent reads is a behaviour change.

## Before a pull request

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```

Numbers in the README and `docs/measurements.md` come from runs anyone can repeat. When a change moves one, rerun it and update the number in the same PR.

## Releasing

A release is built when `main` carries a version that has no release yet. Change `version` in `Cargo.toml` and in
`plugin/.claude-plugin/plugin.json` in a pull request of its own. A
plugin fetches the release of its own version, so none is offered before that release can take it. A release raises only the last number. The owner says when the first or second number changes. A published release is never deleted or changed.
