---
pr: 14263
title: "fix(web): keep the Vitest module cache warm across lockfile changes"
date: 2026-12-06
area: "web"
crates:
  - "web"
  - "xtask_workflows"
paths:
  - "apps/web/vitest.config.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/vars.rs"
severity: ci
source: written
---

# fix(web): keep the Vitest module cache warm across lockfile changes

[#14263](https://github.com/macro-inc/macro/pull/14263), merged _not yet_.

## Symptom

After any change to `bun.lock`, the web unit tests ran with an empty module
cache: on Main Tests run 47598814925, right after #14092 changed the lockfile,
every shard logged `0 entries` and took 201–235 s, against 147–195 s with about
10,500 entries one run earlier. Transform and import dominate those runs, so
test files that import a large graph in their body ran past their time budgets
and failed intermittently.

## Root cause

Two things emptied the cache on every lockfile change. `apps/web/vitest.config.ts`
named the cache directory after a hash of the whole `bun.lock`, so any
dependency change pointed Vitest at a new, empty directory. And Vitest 5.1
itself records the lockfile's hash in the cache's `_metadata.json` and clears
the whole cache when it differs. #13116 only raised the test timeouts to absorb
the cold runs.

## Fix

The cache directory is keyed by the versions of the packages that transform a
module (Vitest, Vite, Rolldown, esbuild, the Solid plugins and Babel preset,
`@babel/core`, `solid-js`) and `tsconfig.json`, and the config removes
`_metadata.json` so Vitest never clears it for a lockfile change. Each entry
stays keyed by its module's content, and Vitest 5.1 retransforms a cached module
whose imports no longer resolve to the same files, so an updated dependency
misses on its own.

## How it was found

Comparing the `vitest module cache: key …, N entries` lines and durations of
Main Tests runs before and after a lockfile change.

## Prevention

Locally, with a fresh cache: cold 7.7 s, warm 2.0 s, and 2.8 s with the cache
still full (589 entries, same key, no "fs cache was cleared") after changing
`bun.lock`. The CI log line still reports the entry count each run.

## Prior art

- #10330 keyed the cache by the lockfile to stop stale transforms across
  branches, which Vitest 5.1 now handles; this keeps its tsconfig key and the
  transform toolchain's versions.
- #13116 raised the test timeout for cold caches; that stays as a margin.
