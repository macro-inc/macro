---
pr: 12167
title: "fix(settings): stabilize the agent invite submit label"
date: 2026-11-25
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/features/settings/components/invite-agent-form.test.tsx"
  - "apps/web/src/features/settings/components/invite-agent-form.tsx"
  - "apps/web/src/features/settings/core/team-agent-add.ts"
  - "apps/web/src/features/settings/invite-to-team-dialog.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/team-agents.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(settings): stabilize the agent invite submit label

[#12167](https://github.com/macro-inc/macro/pull/12167), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The invite submit button put the typed agent name alongside the live computer
rate. Long names could compete with the rate for space in the dialog footer.

## Fix

- Use **Add agent** in every submit state and keep the formatted live rate
  wherever the button already showed a charge.
- Update the invite guide and cover long names, size changes, and no-price
  states.

The existing browser harness shows the long-name case at both viewport
widths after selecting the $80.00/month rate. [Desktop screenshot](https://github.com/macro-inc/macro/blob/pr-assets/12167/desktop-add-agent-long-name.png) · [Phone screenshot](https://github.com/macro-inc/macro/blob/pr-assets/12167/phone-add-agent-long-name.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts`
- `apps/web/src/features/settings/components/invite-agent-form.test.tsx`
- `apps/web/src/features/settings/invite-to-team-dialog.test.tsx`

## Prior art

_not recorded_
