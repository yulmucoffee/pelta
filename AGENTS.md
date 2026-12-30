# Working on Pelta

Pelta is judged on three things: it is light, it does not break, and an agent can use it without being taught. Every change is held to them.

## Code

- Names and structure carry the meaning. A comment says why, never what. No commented-out code.
- Write everything here from scratch. Do not copy code from other projects.
- Every dependency costs size, build time and trust. Add one only when the PR says why nothing smaller works. `cargo deny check` must pass.
- A hook never fails the agent's turn, prints nothing when it has nothing to say, and starts no other program. It adds a line to the journal. What takes longer, such as asking git, is `pelta tend`, which no agent waits for.
- There is one kind of record, a piece of work, and the notes that outlive it. What can be read from git, such as whether work is finished, is not asked of anyone.
- `core/` holds the records and what is told of them, and names no agent program. What differs from one agent to the next is one file in `agents/`. `screen/` is the page and its server.

## What agents read

- Few commands, short output, the same shape every time.
- Every error ends with a `next:` line naming what to run.
- What Pelta says on its own is in `core/say.rs`. It is said once to a session, and only when it bears on what the agent is doing.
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

The plugin in `plugin/` follows a release, since it names the checksums of its files. After one, a pull request of its own sets `version` in both `plugin.json` files and writes `plugin/skills/pelta/release.txt`: the tag on the first line, then the release's `checksums.txt` as it is. That pull request starts from the release's commit, and its last commit puts the id of the one before it into `.claude-plugin/marketplace.json`: people install the plugin from that commit, so that its hooks and the released program know the same commands. `plugin/hooks/` is written by `PELTA_WRITE_PLUGIN=1 cargo test the_plugin_has`.
