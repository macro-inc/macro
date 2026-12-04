---
pr: 5767
title: "fix(crm): hide Open contact unless the team has CRM enabled"
date: 2026-08-20
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/UserTooltip.test.tsx"
  - "apps/web/src/lib/core/component/UserTooltip.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): hide Open contact unless the team has CRM enabled

[#5767](https://github.com/macro-inc/macro/pull/5767), merged 2026-08-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The hover-card **Open contact** action now requires both the `enable-crm` flag and `team.crm_enabled`.

The team query is read inside a local `Suspense` so only that button waits, not the whole tooltip.

[CRM enabled](/opt/cursor/artifacts/open_contact_visible_crm_enabled.mp4)
[CRM disabled](/opt/cursor/artifacts/open_contact_hidden_crm_disabled.mp4)



<div><a href="https://cursor.com/agents/bc-2367abc8-7765-4f96-bccb-370ba9c63dd2?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2367abc8-7765-4f96-bccb-370ba9c63dd2&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/UserTooltip.test.tsx`

## Prior art

_not recorded_
