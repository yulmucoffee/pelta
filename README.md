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
| How long does a hook take? | Reading one row from a local SQLite file: 1.1 to 1.4 ms on Linux, 2.6 to 3.3 ms on macOS, 5.2 to 7.1 ms on Windows (medians). Starting a process and doing nothing takes about 4 ms on Windows | [docs/measurements.md](docs/measurements.md#hook-time) |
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
