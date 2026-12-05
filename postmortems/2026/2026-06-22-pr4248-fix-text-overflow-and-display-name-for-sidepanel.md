---
pr: 4248
title: "fix(core): fix text overflow and display name for sidepanel notifs + refs"
date: 2026-06-22
area: "core"
crates: []
paths:
  - "js/app/packages/core/component/ItemPreview.tsx"
  - "js/app/packages/core/component/NotificationRenderer.tsx"
  - "js/app/packages/core/component/References.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-description.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-row.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix(core): fix text overflow and display name for sidepanel notifs + refs

[#4248](https://github.com/macro-inc/macro/pull/4248), merged 2026-06-22.

## Symptom

Long labels could overflow the side panel, and notification names could fall back to a full address.

## Root cause

`ItemPreview.tsx` did not constrain its inline label, and notification renderers used the default name fallback.

## Fix

`ItemPreview.tsx` bounds and truncates the label, while `References.tsx` lets the text containers grow and shrink within the row. Notification rendering requests the address local part as its display-name fallback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
