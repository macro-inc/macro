# acp-sidecar

## What it is

Bridges WebSocket connections to ACP over stdio in the agent harness container.
Each connection starts its own harness ACP process.

## Start here

- [src/server.rs](src/server.rs)

## Checks

- `cargo test --manifest-path crates/ai/sessions/agent_harness/container/sidecar/Cargo.toml`
