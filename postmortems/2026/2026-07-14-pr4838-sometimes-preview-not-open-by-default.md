---
pr: 4838
title: "fix(inbox): sometimes preview not open by default"
date: 2026-07-14
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(inbox): sometimes preview not open by default

[#4838](https://github.com/macro-inc/macro/pull/4838), merged 2026-07-14.

## Symptom

The new Inbox preview could stay closed on a fresh entry even though its feature flag was enabled.

## Root cause

`SoupView` read the asynchronously resolved flag only during its initial preview-state calculation.

## Fix

`soup-view.tsx` opens the preview once when the flag becomes enabled, provided neither preview state nor a preview entity was persisted. Existing entries restore their stored preview state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
