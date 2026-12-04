---
pr: 8660
title: "fix(mobile): scroll popover sheets down to their footer on phones"
date: 2026-10-23
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(mobile): scroll popover sheets down to their footer on phones

[#8660](https://github.com/macro-inc/macro/pull/8660), merged 2026-10-23.

## Symptom

On phones, editing some recurring events put the Save and Cancel footer beyond the bottom sheet's scrollable area.

## Root cause

The form's clipping panel could shrink as a flex child within the drawer's scroll body, hiding overflow from the scroller.

## Fix

In `PopoverSplitRenderer.tsx`, wrap the touch drawer content in a nonshrinking container. The scroll body can then scroll the full form to the footer.

## How it was found

The PR body records the overflowing form and fixed-height wrapper at a phone viewport.

## Prevention

No new regression test added.

## Prior art

None found.
