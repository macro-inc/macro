---
pr: 11893
title: "fix(ci): repair main's web type check, test selection and wasm builds"
date: 2026-11-23
area: "ci"
crates:
  - "web"
paths:
  - "apps/web/scripts/cached-wasm-build.sh"
  - "apps/web/src/features/agents-view/browser-test/new-conversation.tsx"
  - "tooling/xtask/crates/xtask_nextest_filter/determinator.toml"
severity: ci
source: enriched
---

# fix(ci): repair main's web type check, test selection and wasm builds

[#11893](https://github.com/macro-inc/macro/pull/11893), merged 2026-11-23.

## Symptom

Web type checking, broad Rust test selection, and wasm-dependent end-to-end builds could fail on main.

## Root cause

The conversation fixture imported a replaced provider, the determinator omitted the fuzzer's schema asset, and wasm builds inherited a native linker flag rejected by `rust-lld`.

## Fix

The conversation fixture uses `ChannelDirectoryProvider`, and `determinator.toml` lists `cache-diff-fuzz` for static assets. `cached-wasm-build.sh` keeps native linker flags out of the wasm build.

## How it was found

The failing type check, embedded-assets test, and linker error appeared in CI.

## Prevention

No new regression test added.

## Prior art

None found.
