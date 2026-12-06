---
pr: 10294
title: "fix(mentions): list matching people before a partly typed group mention"
date: 2026-11-11
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
severity: user-facing
source: enriched
---

# fix(mentions): list matching people before a partly typed group mention

[#10294](https://github.com/macro-inc/macro/pull/10294), merged 2026-11-11.

## Symptom

Typing a partial person name in a channel and pressing Enter could insert the channel-wide group mention.

## Root cause

In `useUsersMention.ts`, group prefix matches always preceded people, even for partially typed aliases.

## Fix

Put matching people before group prefix matches. Keep the group first for browsing or an exact alias.

## How it was found

_not recorded_

## Prevention

Add partial and exact alias cases in `useUsersMention.test.ts`.

## Prior art

None found.
