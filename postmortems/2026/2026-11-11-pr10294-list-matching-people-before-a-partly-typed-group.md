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
source: backfilled
---

# fix(mentions): list matching people before a partly typed group mention

[#10294](https://github.com/macro-inc/macro/pull/10294), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

In channel composers the channel-wide group mention (alias `here`) always came first in the mentions menu and matched any prefix of its alias. Typing the start of a name that shares that prefix ("he") and pressing Enter inserted the group instead of the person.

## Fix

- The group leads while browsing and once its alias is typed in full. For a partial alias, people matching the term come first and the group follows them.
- A hook test covers the partial and the full alias.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts`

## Prior art

_not recorded_
