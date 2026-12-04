---
pr: 9444
title: "fix(integrations): stop relinking GitHub from an agent's Connect chip"
date: 2026-11-16
area: "integrations"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/integrations-view.test.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/lib/queries/auth/github-link.ts"
  - "apps/web/src/lib/queries/auth/index.ts"
severity: user-facing
source: backfilled
---

# fix(integrations): stop relinking GitHub from an agent's Connect chip

[#9444](https://github.com/macro-inc/macro/pull/9444), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

An agent reply's **Connect GitHub** chip asks Integrations to connect GitHub whenever GitHub's agent tools read as off, including when the account is already linked and only the tools are disabled. Connecting GitHub relinks the account, which on the web navigates the whole page to GitHub and back, so the click looked like the page unloading.

## Fix

When Integrations receives a GitHub connect request and the account is already linked, it opens GitHub's agent tools page (where they can be turned on) instead of linking again. An unlinked account, or a link status that cannot be read, still starts the link.

Macro agent session: https://macro.com/app/agent/fee7a61c-1ca0-517a-a1f9-a6caf7502cc0

Trigger: task_assigned, task https://macro.com/app/task/01a1a27b-9625-776d-8072-5b7b17f6db7a (fix(github): page unloads when clicking Connect GitHub)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/connections/integrations-view.test.tsx`

## Prior art

_not recorded_
