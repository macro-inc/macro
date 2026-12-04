---
pr: 6700
title: "fix(channel): keep attachment remove button opaque on hover"
date: 2026-09-21
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/Attachments.tsx"
  - "apps/web/src/features/notifications/vitest.config.ts"
  - "apps/web/src/lib/core/vitest.config.ts"
  - "apps/web/src/lib/queries/vitest.config.ts"
severity: user-facing
source: backfilled
---

# fix(channel): keep attachment remove button opaque on hover

[#6700](https://github.com/macro-inc/macro/pull/6700), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Reproduced and verified in a real browser against the local stack, driving Chrome with desktop hover semantics and reading `getComputedStyle` on the hovered button.
- `bunx vitest run` (whole `apps/web` suite): **748 files / 6834 tests passed**.
- `just check` and `bun run type-check` clean.

[xbutton_hover_before_after.mp4](https://cursor.com/agents/bc-3aa402aa-7a31-4730-bc5c-878c95a48fef/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fxbutton_hover_before_after.mp4)

[Before and after: hovering the x button](https://cursor.com/agents/bc-3aa402aa-7a31-4730-bc5c-878c95a48fef/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fxbutton_hover_before_after.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-3aa402aa-7a31-4730-bc5c-878c95a48fef?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-3aa402aa-7a31-4730-bc5c-878c95a48fef&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
