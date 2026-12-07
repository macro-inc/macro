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
source: enriched
---

# fix(macrod): install the TLS provider before dialing the gateway

[#5816](https://github.com/macro-inc/macro/pull/5816), merged 2026-08-21.

## Symptom

The worker panicked on its first secure websocket dial and dropped the webhook delivery connection.

## Root cause

`tokio-tungstenite` selected no Rustls crypto provider. With both provider implementations in the dependency graph, Rustls could not choose one automatically.

## Fix

`coding_agent_worker/Cargo.toml` adds the Rustls dependency. `main.rs` installs the AWS-LC process-wide provider before any gateway dial.

## How it was found

A dev webhook delivery reproduced the Rustls provider panic on a secure connection.

## Prevention

No new regression test added.

## Prior art

None found.
