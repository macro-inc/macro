---
pr: 7801
title: "fix(mentions): defer candidate ranking until the menu opens"
date: 2026-10-13
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(mentions): defer candidate ranking until the menu opens

[#7801](https://github.com/macro-inc/macro/pull/7801), merged 2026-10-13.

## Symptom

Switching channels could gather and rank mention candidates even with the composer menu closed.

## Root cause

The candidate memo in `MentionsMenuInner` read source buckets without checking whether the menu was open.

## Fix

Return an empty candidate list while closed in `MentionsMenu.tsx`. When opened, gather and rank candidates from the current sources.

## How it was found

_not recorded_

## Prevention

`LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx` covers idle closed sources, fresh results after reopening, keyboard selection, and mobile pagination.

## Prior art

None found.
