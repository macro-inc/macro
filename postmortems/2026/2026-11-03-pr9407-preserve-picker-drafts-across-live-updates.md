---
pr: 9407
title: "fix(tags): preserve picker drafts across live updates"
date: 2026-11-03
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/tag-picker-session.ts"
  - "apps/web/src/features/property/tags/tag-sets-context.test.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tags): preserve picker drafts across live updates

[#9407](https://github.com/macro-inc/macro/pull/9407), merged 2026-11-03.

## Symptom

A live tag refresh could discard staged edits or close a picker when sorted insertion pushed its chip past the visible limit.

## Root cause

Remote tag reconciliation replaced draft intent, and the visibility cutoff could remove the chip hosting the picker.

## Fix

Reconcile remote tags with staged additions and removals. Keep the active chip visible until its picker closes or the chip is deleted.

## How it was found

_not recorded_

## Prevention

Cover live insertion and deletion rollback in `apps/web/src/features/property/tags/tag-sets-context.test.tsx`.

## Prior art

- [#9400](https://github.com/macro-inc/macro/pull/9400): previously stabilized the live tag UI during refreshes.
