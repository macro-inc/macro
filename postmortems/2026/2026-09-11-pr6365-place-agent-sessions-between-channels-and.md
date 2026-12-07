---
pr: 6365
title: "fix(agents): place agent sessions between channels and companies in @ menu"
date: 2026-09-11
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(agents): place agent sessions between channels and companies in @ menu

[#6365](https://github.com/macro-inc/macro/pull/6365), merged 2026-09-11.

## Symptom

Recent agent sessions appeared above People in the mentions menu.

## Root cause

`MentionsMenuInner` listed the agent-session bucket before the people and document buckets.

## Fix

`MentionsMenu.tsx` places Recent agent sessions between Channels and Companies. The channel and document agent guides record the same order.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
