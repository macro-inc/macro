---
pr: 3158
title: "fix(mentions): rank users/groups first on mobile mention menu"
date: 2026-05-08
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.ts"
severity: user-facing
source: enriched
---

# fix(mentions): rank users/groups first on mobile mention menu

[#3158](https://github.com/macro-inc/macro/pull/3158), merged 2026-05-08.

## Symptom

In the mobile mentions menu, recently used documents and channels pushed people and groups down the list.

## Root cause

The mobile branch in `MentionsMenu.tsx` sent all result kinds to one freshness-weighted search without a people or group boost.

## Fix

Move ranking into `sortMobileMentions` and add user and group boosts while retaining freshness scoring. Use that helper for the combined mobile results.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/utils/mobileSort.test.ts` covers boosting a user over an equally fresh document and keeping stale users from being pinned over fresher results.

## Prior art

- [#2718](https://github.com/macro-inc/macro/pull/2718): It introduced interleaved freshness ranking for mobile mentions.
