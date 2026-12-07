---
pr: 4683
title: "fix(local): nix-shell DATABASE_URL overlay and lexical_service image deps"
date: 2026-07-09
area: "local"
crates: []
paths:
  - "docker-compose.yml"
  - "js/bun.lock"
  - "js/lexical-service/package.json"
  - "nix/cloud-storage.nix"
  - "rust/cloud-storage/tools/xtask/crates/xtask_local/src/local/env_layer.rs"
  - "rust/cloud-storage/tools/xtask/crates/xtask_local/src/local/env_layer/test.rs"
severity: user-facing
source: enriched
---

# fix(local): nix-shell DATABASE_URL overlay and lexical_service image deps

[#4683](https://github.com/macro-inc/macro/pull/4683), merged 2026-07-09.

## Symptom

Several local services timed out connecting to Postgres under the Nix shell, and the local Lexical image failed to resolve dependencies at startup.

## Root cause

`env_layer` allowed the shell's local database URL to override the container URL in local mode. The image installed only its declared dependencies and ran the bundle from outside the directory containing them.

## Fix

The environment overlay rejects local-infrastructure database URLs in all modes. `js/lexical-service/package.json` declares the needed dependencies, and `docker-compose.yml` builds the bundle under the app directory.

## How it was found

Container inspection exposed the URL overlay. The Lexical container reported unresolved imports during rebuild and startup.

## Prevention

`rust/cloud-storage/tools/xtask/crates/xtask_local/src/local/env_layer/test.rs` verifies local defaults are ignored and non-local overrides remain valid.

## Prior art

- [#3139](https://github.com/macro-inc/macro/pull/3139): addressed running Lexical and sync services in the local stack.
