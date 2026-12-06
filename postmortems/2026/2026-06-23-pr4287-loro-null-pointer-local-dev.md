---
pr: 4287
title: "fix: loro null pointer local dev"
date: 2026-06-23
area: "repo"
crates: []
paths:
  - "js/app/packages/app/vite.base.ts"
severity: user-facing
source: enriched
---

# fix: loro null pointer local dev

[#4287](https://github.com/macro-inc/macro/pull/4287), merged 2026-06-23.

## Symptom

Local frontend development could hit CRDT container-handle panics when binding a document to its mirror.

## Root cause

Vite pre-bundled one copy of the CRDT WASM package while its plugin loaded a second copy from linked workspace code, so handles crossed WASM memories.

## Fix

`createAppViteConfig` in `vite.base.ts` excludes the CRDT package from dependency pre-bundling. The app and the linked code use the same plugin-loaded instance.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
