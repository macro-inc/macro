---
pr: 6477
title: "fix(agents): focus model catalog search when the picker opens"
date: 2026-09-16
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): focus model catalog search when the picker opens

[#6477](https://github.com/macro-inc/macro/pull/6477), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `vitest` coverage for open + reopen focus, including Kobalte’s deferred collection autofocus
- `just check`
- Browser: click the agent model pill, type without clicking search — list filters


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-9bf851d7-4e89-44e6-a9a0-907ea472073e?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9bf851d7-4e89-44e6-a9a0-907ea472073e&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
