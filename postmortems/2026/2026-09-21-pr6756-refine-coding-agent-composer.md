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
source: backfilled
---

# fix: refine coding agent composer

[#6756](https://github.com/macro-inc/macro/pull/6756), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Make coding model selection expand the Home and Agents composer downward with a repo/branch bar above it. Keep the heading fixed, match input widths, and move attachments to a left-aligned plus button.

Verified both views in the browser, focused composer tests, and `just check`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`

## Prior art

_not recorded_
