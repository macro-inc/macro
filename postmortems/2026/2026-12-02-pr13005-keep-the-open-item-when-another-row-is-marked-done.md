---
pr: 13005
title: "fix(home): keep the open item when another row is marked done"
date: 2026-12-02
area: "home"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/home.mdx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "apps/web/src/features/home/home-open-row.test.ts"
  - "apps/web/src/features/home/home-open-row.ts"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-create-reminder-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-create-reminder-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/open-entity.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(home): keep the open item when another row is marked done

[#13005](https://github.com/macro-inc/macro/pull/13005), merged 2026-12-02.

## Symptom

Marking a different Home row done could replace the item the user was previewing. Undo could also open the marked row.

## Root cause

The action assumed focused row and open preview represented the same item, even though the context menu or touch gesture moved focus first.

## Fix

Home exposes the open entity separately from the currently focused row. Mark done preserves that preview and restores its row focus when another item is marked.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/home/home-open-row.test.ts` and `apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts` cover preview identity and mark-done navigation.

## Prior art

None found.
