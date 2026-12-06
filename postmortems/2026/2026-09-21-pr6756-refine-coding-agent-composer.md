---
pr: 6756
title: "fix: refine coding agent composer"
date: 2026-09-21
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/agents-view.css"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/views/RepositoryPicker.tsx"
  - "apps/web/src/features/channel/Input/InputActions.tsx"
  - "apps/web/src/features/inbox-view/components/HomeChatStart.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix: refine coding agent composer

[#6756](https://github.com/macro-inc/macro/pull/6756), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ChatComposer.tsx` puts the repository and branch controls above the coding composer and uses a left-aligned plus button for attachments. `agents-view.css` and `HomeChatStart.tsx` anchor the heading so the composer expands downward in both views.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6562](https://github.com/macro-inc/macro/pull/6562): Introduced shared Home and Agents composer behavior and repository selection.
