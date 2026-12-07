---
pr: 13366
title: "fix(agents): an agent being invited lasts only while its creator is open"
date: 2026-12-03
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-creator/AGENTS.md"
  - "apps/web/src/features/agent-creator/agent-creator-view.tsx"
  - "apps/web/src/features/agent-creator/primitives/agent-drafts.test.ts"
  - "apps/web/src/features/agent-creator/primitives/agent-drafts.ts"
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/browser-test/teammate-agents/teammate-agents.browser.e2e.ts"
  - "apps/web/src/features/agents-view/primitives/open-teammate-dm.test.ts"
  - "apps/web/src/features/agents-view/primitives/open-teammate-dm.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
  - "apps/web/src/lib/i18n/locales/en/team-agents.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(agents): an agent being invited lasts only while its creator is open

[#13366](https://github.com/macro-inc/macro/pull/13366), merged 2026-12-03.

## Symptom

Leaving the agent creator could leave an unfinished row in Agents, and opening it from a teammate DM could keep that teammate's screen split attached.

## Root cause

The in-memory draft was not dismissed on creator cleanup, and the draft open path retained the previous DM's screen split.

## Fix

Dismiss unsaved drafts when the creator leaves or through the row's dismiss action. Close the previous screen split in `createOpenTeammateDm` when opening a draft.

## How it was found

_not recorded_

## Prevention

Add draft cleanup and navigation tests in `agent-drafts.test.ts` and `open-teammate-dm.test.ts`, and extend the teammate Agents browser suite.

## Prior art

None found.
