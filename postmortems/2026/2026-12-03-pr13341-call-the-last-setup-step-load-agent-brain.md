---
pr: 13341
title: "fix(team-agents): call the last setup step Load agent brain"
date: 2026-12-03
area: "team-agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/features/settings/core/team-agent-setup.test.ts"
  - "apps/web/src/features/settings/core/team-agent-setup.ts"
  - "apps/web/src/lib/i18n/locales/en/team-agents.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(team-agents): call the last setup step Load agent brain

[#13341](https://github.com/macro-inc/macro/pull/13341), merged 2026-12-03.

## Symptom

The final agent teammate setup step was labeled Says hello, even while setup was still running.

## Root cause

`agentSetupStages` used a `hello` stage and the `setupSaysHello` label for the initialization step.

## Fix

`team-agent-setup.ts` renames the stage to `brain`, and the English locale labels it Load agent brain. The checklist and failure state use that wording.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/core/team-agent-setup.test.ts` and `browser-test/team-agents/team-agents.browser.e2e.ts` update the step expectations.

## Prior art

None found.
