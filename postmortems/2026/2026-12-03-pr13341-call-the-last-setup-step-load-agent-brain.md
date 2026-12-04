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
source: backfilled
---

# fix(team-agents): call the last setup step Load agent brain

[#13341](https://github.com/macro-inc/macro/pull/13341), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The last step of an agent teammate's setup read **Says hello**, naming what the agent does once it is up rather than the step it is on.

## Fix

That step now reads **Load agent brain** everywhere it shows: the DM's setup checklist, a failed setup ("Its computer is set up and connected." under it), and the phone layout. The key is `teamAgents.setupLoadBrain` and the stage id is `brain`. The agent's hello in the DM is unchanged. Docs: `docs/agent-guide/settings.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts`
- `apps/web/src/features/settings/core/team-agent-setup.test.ts`

## Prior art

_not recorded_
