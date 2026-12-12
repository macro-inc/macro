---
pr: 1238
title: "fix(agent-permissions): undo only a failed edit's own targets"
date: 2026-12-12
area: "agent-permissions"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-permissions/AGENTS.md"
  - "apps/web/src/features/agent-permissions/core/policy-table.ts"
  - "apps/web/src/features/agent-permissions/queries/policy-cache.test.ts"
  - "apps/web/src/features/agent-permissions/queries/policy-cache.ts"
  - "apps/web/src/features/agent-permissions/queries/policy.ts"
severity: user-facing
source: written
---

# fix(agent-permissions): undo only a failed edit's own targets

[#1238](https://github.com/macro-inc/macro-internal/pull/1238).

## Symptom

Toggling two permissions in quick succession on Settings → Agents: if the
second saved and the first then failed, the second toggle snapped back on
screen although the server kept it, until the policy was refetched.

## Root cause

The edit mutation's `onMutate` snapshotted every cached policy on the
`policyId`, and `onError` wrote that whole snapshot back. The snapshot
predates every edit that started later, so restoring it erased any of them
that had already saved.

## Fix

`onError` now rebuilds each cached policy from its current entries with
`undoUpdate`: only the targets the failed update named get their pre-edit
entry back (or none). The cache callbacks moved to `queries/policy-cache.ts`
and take the `QueryClient`, so a test drives them with a real one.

## How it was found

Code reading of the optimistic update in `queries/policy.ts`.

## Prevention

`policy-cache.test.ts` runs two edits through `MutationObserver`, saves the
second, rejects the first, and checks the cache keeps the second's entry; it
fails against the whole-snapshot restore.

## Prior art

- [#14895](https://github.com/macro-inc/macro/pull/14895): another optimistic
  UI update whose failure path restored the wrong state; same lesson, roll
  back exactly what the failed call changed.
- [#938](https://github.com/macro-inc/macro-internal/pull/938): built the
  allow/ask/deny toggles this edit path serves.
