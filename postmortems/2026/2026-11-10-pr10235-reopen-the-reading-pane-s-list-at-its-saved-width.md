---
pr: 10235
title: "fix(email): reopen the reading pane's list at its saved width"
date: 2026-11-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.detail.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/view-shell-layout.ts"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/email-view/use-reading-pane-list-width.test.ts"
  - "apps/web/src/features/email-view/use-reading-pane-list-width.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): reopen the reading pane's list at its saved width

[#10235](https://github.com/macro-inc/macro/pull/10235), merged 2026-11-10.

## Symptom

After dragging the email reading-pane divider, reloading reopened the message list at a different width.

## Root cause

`ViewShell.Main` used the saved width only as an initial share. Adding the detail pane introduced another share and scaled the list down.

## Fix

`ViewShell.tsx` holds the saved main width when allocating space alongside detail. The email view persists the divider width through `use-reading-pane-list-width.ts`.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ViewShell.detail.test.tsx` and `apps/web/src/features/email-view/use-reading-pane-list-width.test.ts` cover detail layout and width persistence.

## Prior art

None found.
