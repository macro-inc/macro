---
pr: 5851
title: "fix(xtask_local): isolate sdk webhook ssh from user config"
date: 2026-08-22
area: "xtask_local"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/sdk_webhook.rs"
  - "tooling/xtask/crates/xtask_local/src/local/sdk_webhook/test.rs"
severity: internal
source: enriched
---

# fix(xtask_local): isolate sdk webhook ssh from user config

[#5851](https://github.com/macro-inc/macro/pull/5851), merged 2026-08-22.

## Symptom

Local stack startup could fail at the SDK webhook relay with SSH exit 255.

## Root cause

The SSH child read host configuration containing an unsupported `UseKeychain` option, and the launcher discarded stderr.

## Fix

Build an isolated SSH argument list in `sdk_webhook.rs` and include stderr on startup failure. This lets the local relay start independently of the user's SSH configuration.

## How it was found

The failure was reproduced with OpenSSH against a config containing the option.

## Prevention

Added the SSH isolation regression in `sdk_webhook/test.rs`.

## Prior art

- [#5325](https://github.com/macro-inc/macro/pull/5325): Added the local SDK webhook relay path.
