---
pr: 11309
title: "fix(starter-agent): trace the script checker's build and say where it is made"
date: 2026-11-20
area: "starter-agent"
crates:
  - "starter-agent"
paths:
  - "packages/starter-agent/ENGINEERING.md"
  - "packages/starter-agent/index.ts"
severity: user-facing
source: enriched
---

# fix(starter-agent): trace the script checker's build and say where it is made

[#11309](https://github.com/macro-inc/macro/pull/11309), merged 2026-11-20.

## Symptom

A failed routine script checker build had no dedicated trace. A broken TypeScript config could fail scripts after startup without triggering rollback.

## Root cause

The checker builds lazily on first use and its build was uninstrumented.

## Fix

Wrap the checker construction in an `agent.script_checker.build` span and record its outcome. Update `packages/starter-agent/ENGINEERING.md` to explain the first-use failure and when it is retried.

## How it was found

The follow-up came from review of the lazy checker change.

## Prevention

No new regression test added.

## Prior art

- [#11295](https://github.com/macro-inc/macro/pull/11295): introduced the lazy checker behavior examined in review.
