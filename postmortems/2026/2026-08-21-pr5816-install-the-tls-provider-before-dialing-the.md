---
pr: 5816
title: "fix(macrod): install the TLS provider before dialing the gateway"
date: 2026-08-21
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "Cargo.lock"
  - "crates/coding_agent_worker/Cargo.toml"
  - "crates/coding_agent_worker/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): install the TLS provider before dialing the gateway

[#5816](https://github.com/macro-inc/macro/pull/5816), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`macrod` panics on its first `wss` dial of the runtime gateway:

```
thread 'tokio-rt-worker' panicked at rustls-0.23.40/src/crypto/mod.rs:249:14:
Could not automatically determine the process-level CryptoProvider from Rustls crate features.
```

`tokio-tungstenite`'s `rustls-tls-webpki-roots` feature selects no crypto provider, and with both `ring` and `aws-lc-rs` in the workspace graph rustls 0.23 refuses to pick one. `agent_harness` already installs `aws_lc_rs` for its outbound clients; the daemon needs the same, since nothing else in its process does it.

The failure mode is unpleasant: the panic lands in the tokio worker serving the webhook delivery, so the POST is answered by a dropped connection. The daemon creates the session, never dials, and the deliverer redelivers straight back into the panic.

It never fires locally — a local stack's gateway is `ws://localhost`, no TLS — so it only shows up the first time a bot is served against a real deployment.

## How it was found

_not recorded_

## Prevention

- `cargo test -p coding_agent_worker` (19 passed)
- `just clippy` on the crate, `cargo fmt`
- Manually: `macrod --config macro.dev.toml` against `agent-harness-dev`, a signed `agent_trigger.new` delivery, opencode answers into the dev channel

## Prior art

_not recorded_
