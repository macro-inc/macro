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
source: backfilled
---

# fix(local): nix-shell DATABASE_URL overlay and lexical_service image deps

[#4683](https://github.com/macro-inc/macro/pull/4683), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Running `just run_local` from inside `nix develop` left nine services in `Exited (1)` with `could not connect to db: pool timed out while waiting for an open connection`, while email/sync stayed healthy. `docker inspect` on a dead container showed `DATABASE_URL=postgres://...@localhost:5432/macrodb` next to `MACRO_DB_URL=postgres://...@postgres:5432/macrodb`: the nix devShell's sqlx convenience default was overlaying the container-side URL, and the `env_layer` guard only covered run-dev. The overlay now rejects local-infra `DATABASE_URL` values in all modes.

Rebuilding the lexical_service image then failed at startup with `Could not resolve: "fast-xml-parser"` (then `ts-pattern`) from `/app/lexical-core/...` — the image installs only lexical-service's package.json before symlinking lexical-core in, so lexical-core's runtime deps must be declared there too (workspace hoisting hides this on the host). With deps added it died with `ENOENT while resolving package 'loro-crdt' from '/tmp/server.js'`: bun resolves the external import relative to the bundle path, so the bundle now lands under `/app` where `node_modules` is reachable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
