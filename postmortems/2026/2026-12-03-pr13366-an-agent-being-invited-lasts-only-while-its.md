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
source: backfilled
---

# fix(agents): an agent being invited lasts only while its creator is open

[#13366](https://github.com/macro-inc/macro/pull/13366), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Once **+** started the agent creator, its **New agent / Not added yet** row stayed in the Agents list after the creator was left. And opening the creator from a teammate's DM kept that teammate's screen split (its desktop) attached beside the draft.

## Fix

- The draft is UI state only: in this tab's memory, never stored (no storage, cache entries or server rows exist for it). Closing the creator without **Add** ends it (`dismissAgentDraft` on the creator's cleanup), and the row has an X (**Dismiss <name>**) that ends it at once. An added agent keeps its row until its own DM is listed, as before, and never counts toward Agents N.
- Opening a draft in the Agents pane closes any agent screen split beside it (`createOpenTeammateDm`): an agent being invited has no computer.

Tests: unit cases for `dismissAgentDraft` and for opening a draft without the screen split; the teammate-agents browser suite dismisses a draft with its X and starts a new one. Docs: `ai-chat.md`, `settings.md`, agent-creator and agents-view `AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-creator/primitives/agent-drafts.test.ts`
- `apps/web/src/features/agents-view/browser-test/teammate-agents/teammate-agents.browser.e2e.ts`
- `apps/web/src/features/agents-view/primitives/open-teammate-dm.test.ts`

## Prior art

_not recorded_
