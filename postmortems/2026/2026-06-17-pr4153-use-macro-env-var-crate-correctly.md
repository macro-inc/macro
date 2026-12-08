---
pr: 4153
title: "fix(agent): use macro_env_var crate correctly"
date: 2026-06-17
area: "agent"
crates: []
paths:
  - ".github/workspace-dep-closures.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/agent/Cargo.toml"
  - "rust/cloud-storage/agent/src/agent_loop.rs"
  - "rust/cloud-storage/agent/src/completion.rs"
  - "rust/cloud-storage/agent/src/lib.rs"
  - "rust/cloud-storage/agent/src/provider_env.rs"
  - "rust/cloud-storage/macro_env_var/src/lib.rs"
  - "rust/cloud-storage/macro_env_var/src/tests.rs"
severity: user-facing
source: enriched
---

# fix(agent): use macro_env_var crate correctly

[#4153](https://github.com/macro-inc/macro/pull/4153), merged 2026-06-17.

## Symptom

Agent provider clients could fail to initialize when their credentials were supplied through `APP_SECRETS_JSON`.

## Root cause

The agent loop and completion router used the provider library's environment helpers, which did not use `macro_env_var`.

## Fix

Both callers now use `agent/src/provider_env.rs` to construct the Anthropic and OpenAI clients. The helpers resolve settings through `macro_env_var`, with support for the secret bundle and ordinary environment variables.

## How it was found

_not recorded_

## Prevention

`macro_env_var/src/tests.rs` adds coverage for the updated environment readers.

## Prior art

None found.
