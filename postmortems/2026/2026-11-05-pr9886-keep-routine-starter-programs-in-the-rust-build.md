---
pr: 9886
title: "fix(nix): keep routine starter programs in the Rust build source"
date: 2026-11-05
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): keep routine starter programs in the Rust build source

[#9886](https://github.com/macro-inc/macro/pull/9886), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

`crates/routine_program` embeds its starter programs with `include_str!` (`src/starters/*.ts`), but the cloud storage Nix source filter drops `.ts` files. Every deploy build that depends on the crate (email-service, document-storage-service, agent-harness-service) fails with `couldn't read crates/routine_program/src/starters/inbox.ts`.

## Fix

Keep only `crates/routine_program/src/starters/*.ts` in the Nix source filter. Matching every `.ts` file would pull the web app's TypeScript into the Rust source hash.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
