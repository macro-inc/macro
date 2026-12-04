---
pr: 12163
title: "fix(email): keep a tab's Mail filters when its view mounts again"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/persistence.test.ts"
  - "apps/web/src/features/email-view/persistence.ts"
severity: user-facing
source: enriched
---

# fix(email): keep a tab's Mail filters when its view mounts again

[#12163](https://github.com/macro-inc/macro/pull/12163), merged 2026-11-25.

## Symptom

An open Mail tab could lose its filters and inbox selection after a second browser tab loaded a newer build.

## Root cause

Cache takeover temporarily unmounted the older tab's Mail view without changing its split entry. The remount restored profile-wide localStorage because the active entry had not recorded its own state.

## Fix

Add `createEntryRecorder` in `features/email-view/persistence.ts` to capture filter and search state as it changes and on entry changes. Restore the inbox choice alongside the tab's saved view state.

## How it was found

_not recorded_

## Prevention

Add remount and entry behavior coverage in `persistence.test.ts`, `email-view-context.test.tsx` and `email-search-navigation.test.tsx`.

## Prior art

None found.
