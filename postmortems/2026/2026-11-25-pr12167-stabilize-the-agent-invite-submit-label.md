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
source: enriched
---

# fix(settings): stabilize the agent invite submit label

[#12167](https://github.com/macro-inc/macro/pull/12167), merged 2026-11-25.

## Symptom

A long agent name could crowd the live computer rate in the invite dialog footer.

## Root cause

In `invite-agent-form.tsx`, the submit label included the typed agent name alongside the rate.

## Fix

Use the fixed “Add agent” label across states. Preserve the formatted price for chargeable selections.

## How it was found

_not recorded_

## Prevention

Add long-name, rate-change, and no-price cases in `invite-agent-form.test.tsx` and `team-agents.browser.e2e.ts`.

## Prior art

None found.
