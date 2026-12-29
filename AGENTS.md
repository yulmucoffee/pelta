# Working on Pelta

Pelta is judged on three things: it is light, it does not break, and an agent can use it without being taught. Every change is held to them.

## Code

- Names and structure carry the meaning. A comment says why, never what. No commented-out code.
- Write everything here from scratch. Do not copy code from other projects.
- Every dependency costs size, build time and trust. Add one only when the PR says why nothing smaller works. `cargo deny check` must pass.
- A hook never fails the agent's turn, prints nothing when it has nothing to say, and starts no other program. The one exception: on a computer that is in a team, it starts Pelta's own `sync` when none is running.
- `core/` holds requests, the store and the rules that stop a loop, and names no agent program. What differs from one agent to the next is one file in `agents/`. `screen/` is the page and its server. `team/` is everything between teammates: what passes through the team's repository is signed, numbered and sealed, and nothing read from it is trusted for having been there.

## What agents read

- Few commands, short output, the same shape every time.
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

A release is built when `main` carries a version that has no release yet. Change `version` in `Cargo.toml` in a pull request of its own. A release raises only the last number. The owner says when the first or second number changes. A published release is never deleted or changed.
