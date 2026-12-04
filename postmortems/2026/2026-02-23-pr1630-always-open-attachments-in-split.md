---
pr: 1630
title: "fix(email): Always open attachments in split"
date: 2026-02-23
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/AttachmentPill.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
severity: user-facing
source: enriched
---

# fix(email): Always open attachments in split

[#1630](https://github.com/macro-inc/macro/pull/1630), merged 2026-02-23.

## Symptom

Clicking an email attachment without holding Shift did not request a new split.

## Root cause

`MessageContainer.tsx` assigned `preferNewSplit` from the click event's `shiftKey` property.

## Fix

The attachment click handler always requests a new split. `AttachmentPill.tsx` now passes only the detected file type to the callback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1416](https://github.com/macro-inc/macro/pull/1416): previously addressed which actions open in the same split or a new split.
