---
pr: 13264
title: "fix(agent-creator): keep the step card one height"
date: 2026-12-03
area: "agent-creator"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-creator/AGENTS.md"
  - "apps/web/src/features/agent-creator/components/character-steps.tsx"
  - "apps/web/src/features/agent-creator/components/confirm-step.tsx"
  - "apps/web/src/features/agent-creator/components/creator-footer.tsx"
  - "apps/web/src/features/agent-creator/components/name-step.tsx"
  - "apps/web/src/features/agent-creator/views/shared/creator-form.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/lib/i18n/locales/en/agent-creator.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(agent-creator): keep the step card one height

[#13264](https://github.com/macro-inc/macro/pull/13264), merged 2026-12-03.

## Symptom

Moving through agent creator steps could shift the footer, and saving the face picture added a line that moved it again.

## Root cause

Each step determined the card height separately, and the face save status grew the content area.

## Fix

The creator keeps each step mounted in one grid cell with inactive steps hidden and inert. `creator-footer.tsx` shows picture saving on Next, and failure controls use reserved space.

## How it was found

_not recorded_

## Prevention

`team-agents.browser.e2e.ts` checks footer position across steps and during picture saving at desktop and phone widths.

## Prior art

None found.
