# Pelta

A light layer that lets coding agents work together, whoever makes them and whoever runs them.

One person with Codex in one window and Antigravity in the other should not have to carry test
results and requests between them by hand. Two to ten people, each running their own agents, should
not find out about a clash at merge time. Pelta connects the agent sessions people already use
through their hooks, keeps a small shared state, and stays out of the way.

**Status: before the first version.** Nothing here is usable yet. The repository currently holds
step 0: measurements that decide whether the design's targets are reachable.

## What is measured so far

| Question | Result | Where |
| --- | --- | --- |
| How long does a hook take? | 1.0 ms doing nothing, 1.4 ms reading one row from a local SQLite file (median, Linux) | [docs/measurements.md](docs/measurements.md#hook-time) |
| How big is the binary? | 0.28 MB without SQLite, 2.13 MB with it | [docs/measurements.md](docs/measurements.md#binary-size) |
| Can an agent approve a request on its owner's behalf in Claude Code? | No, in the three ways tried | [docs/measurements.md](docs/measurements.md#claude-code) |

## Run the measurements

```sh
cargo build --release -p pelta-cli --features probe-sqlite
cargo run --release -p pelta-probe -- target/release/pelta 1000 /tmp/pelta-probe.db
measure/claude-code/run.sh        # needs a signed-in `claude` and python3
```

## License

[Apache 2.0](LICENSE). Contributions need no CLA.
