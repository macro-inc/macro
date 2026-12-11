---
pr: 937
title: "fix(agent-permissions): show only the summary on the blocked-by-permissions card"
date: 2026-12-11
area: "agent-permissions"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-permissions/components/blocked-by-permissions-card.tsx"
  - "apps/web/tests/ui/agent-permissions/cards.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(agent-permissions): show only the summary on the blocked-by-permissions card

[#937](https://github.com/macro-inc/macro-internal/pull/937).

## Symptom

When permissions blocked an agent's program, the chat card listed every denied
SDK method under its summary sentence, one row each: dozens of rows for a
broad program.

## Root cause

`BlockedByPermissionsCard` rendered `MethodList` for all denied methods,
although the summary sentence already says what the agent couldn't do.

## Fix

Drop the method list from the card; it shows the title, the summary and the
Edit permissions button.

## How it was found

User report with a screenshot of the card.

## Prevention

The card gallery's browser test asserts the blocked card has no method rows.

## Prior art

None found.
