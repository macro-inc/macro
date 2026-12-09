---
pr: 7872
title: "fix(channels): prevent Recent agent preview remount loop"
date: 2026-10-09
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): prevent Recent agent preview remount loop

[#7872](https://github.com/macro-inc/macro/pull/7872), merged 2026-10-09.

## Symptom

Chats → Recent could freeze when a latest-message preview contained an agent-session mention.

## Root cause

`StaticMarkdown.tsx` called `AgentSessionMentionDecorator` directly, making synchronous query reads dependencies of the enclosing render effect. Preview updates repeatedly remounted the mention and reacquired the query.

## Fix

The static renderer creates the decorator through JSX, giving it its own Solid component boundary. Titles can then change without remounting the mention.

## How it was found

A new regression test reproduced the remount before the fix.

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx` checks DOM identity and mount count after a preview update.

## Prior art

None found.
