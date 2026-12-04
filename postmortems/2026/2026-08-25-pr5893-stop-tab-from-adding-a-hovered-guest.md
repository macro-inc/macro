---
pr: 5893
title: "fix(calendar): stop Tab from adding a hovered guest"
date: 2026-08-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): stop Tab from adding a hovered guest

[#5893](https://github.com/macro-inc/macro/pull/5893), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

The guests pill remapped Tab to Enter. Opening the list shows every contact. Hover moves the highlighted row. Tab then committed that contact even when the typed prefix did not match them.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

No guest-pill test harness exists. I did not add one for a ten-line deletion.

`rg` on `EventPropertyPills.tsx` finds no Tab-to-Enter remap. `RecipientSelector.tsx` still has its Enter dispatch at line 823.

I did not drive the composer in a browser. The product stack is not up, and the change is the missing key remap.


<div><a href="https://cursor.com/agents/bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2891aa86-4fe5-45bb-a92f-6e5a08588b74&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
