---
pr: 7285
title: "fix(web): keep the PR breadcrumb caret off the title"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.test.tsx"
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.tsx"
severity: user-facing
source: backfilled
---

# fix(web): keep the PR breadcrumb caret off the title

[#7285](https://github.com/macro-inc/macro/pull/7285), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `vitest run src/components/view-shell/ViewBreadcrumbs.test.tsx`
- Headless layout check of the same flex rules: the label overlapped the caret by 12px before, and by 0px after


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-c19c9a81-ba6c-4d83-9ce3-553b5bffd771?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c19c9a81-ba6c-4d83-9ce3-553b5bffd771&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
