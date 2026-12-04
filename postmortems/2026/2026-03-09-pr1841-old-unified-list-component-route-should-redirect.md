---
pr: 1841
title: "fix: old unified list component route should redirect to inbox"
date: 2026-03-09
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
severity: user-facing
source: enriched
---

# fix: old unified list component route should redirect to inbox

[#1841](https://github.com/macro-inc/macro/pull/1841), merged 2026-03-09.

## Symptom

Opening the old unified-list route still rendered a Unified list view.

## Root cause

`componentRegistry.tsx` mapped the legacy `unified-list` component ID directly to `SoupView`.

## Fix

`js/app/packages/app/component/split-layout/componentRegistry.tsx` registers `RedirectSplit` for the legacy ID. On mount it replaces that split's content with the Inbox component.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
