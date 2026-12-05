---
pr: 2695
title: "fix(fe-notifs): add metion info to create thread calls"
date: 2026-04-20
area: "fe-notifs"
crates: []
paths:
  - "js/app/packages/block-md/comments/commentOperations.ts"
  - "js/app/packages/block-md/comments/commentsResource.ts"
  - "js/app/packages/block-pdf/store/comments/commentOperations.ts"
  - "js/app/packages/block-pdf/store/commentsResource.ts"
  - "js/app/packages/core/comments/Thread.tsx"
severity: user-facing
source: enriched
---

# fix(fe-notifs): add metion info to create thread calls

[#2695](https://github.com/macro-inc/macro/pull/2695), merged 2026-04-20.

## Symptom

New Markdown and PDF comment threads lost mention data from the composer.

## Root cause

The comment operations passed the text and anchor or placement to the create helpers but omitted `mentions`.

## Fix

The Markdown and PDF `commentOperations.ts` paths forward `mentions` on thread creation. The corresponding `commentsResource.ts` helpers accept it and include it in the create request.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
