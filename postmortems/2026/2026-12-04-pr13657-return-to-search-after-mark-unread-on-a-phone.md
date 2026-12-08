---
pr: 13657
title: "fix(mail): return to Search after Mark unread on a phone"
date: 2026-12-04
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/block-email/EmailBlockAdapter.tsx"
  - "apps/web/src/features/block-email/mobile-list-exits.test.ts"
  - "apps/web/src/features/block-email/mobile-list-exits.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-04-pr13657-return-to-search-after-mark-unread-on-a-phone.md"
severity: user-facing
source: written
---

# fix(mail): return to Search after Mark unread on a phone

[#13657](https://github.com/macro-inc/macro/pull/13657), merged 2026-12-04.

## Symptom

On a phone, Mark unread from the title menu of a mail opened from Search left
the mail open, while on a computer it returns to Search. Delete already
returned to Search on a phone.

## Root cause

On a phone, Search opens a mail as the email block, not Mail's detail view.
The block's `mobileList` (#11430) handed its title menu only `onDeleted`, so
Mark unread had nowhere to go. #13596 gave the desktop thread its exits back to
Search but did not touch the block.

## Fix

`mobileList` takes its exits from `mobileListExits`, which also goes back after
Mark unread when the list behind the mail is Search. From other lists (Home,
Tasks) the mail stays open, as Mark unread does there on a computer.

## How it was found

Found during the dev check of #13596 on a phone.

## Prevention

`mobile-list-exits.test.ts` checks, for every list, that Delete goes back and
Mark unread goes back only for Search.

## Prior art

- #11430 returned to the phone list after Delete; this adds Mark unread for
  Search.
- #13596 returns a desktop thread opened from Search to Search after Trash and
  Mark unread.
