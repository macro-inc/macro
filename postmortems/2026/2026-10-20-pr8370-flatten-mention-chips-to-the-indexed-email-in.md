---
pr: 8370
title: "fix(search): flatten mention chips to the indexed email in search queries"
date: 2026-10-20
area: "search"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "packages/lexical-core/tests/mentions.test.ts"
  - "packages/lexical-core/utils/parsers.ts"
severity: user-facing
source: backfilled
---

# fix(search): flatten mention chips to the indexed email in search queries

[#8370](https://github.com/macro-inc/macro/pull/8370), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Searching `@Gabriel` in the Search view found nothing because the chip flattened to the display name while the channel index holds the mention as the email (`PlainTextFormatter::format_user`); that drift dates to #5624. The search bar now flattens its query with `markdownToSearchText`, which mirrors the backend formatter for user mentions and otherwise matches `markdownToPlainText`, so a mention chip sends `user@example.com` and matches mention-only replies again. Turning mention chips into `channel_filters.mentions` instead of text is tracked separately.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/mentions.test.ts`

## Prior art

_not recorded_
