---
pr: 2021
title: "fix(email): open links in new tab instead of navigating current tab"
date: 2026-03-18
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
severity: user-facing
source: enriched
---

# fix(email): open links in new tab instead of navigating current tab

[#2021](https://github.com/macro-inc/macro/pull/2021), merged 2026-03-18.

## Symptom

Clicking a link in an HTML email navigated the current browser tab.

## Root cause

`EmailMessageBody` mounted the HTML inside a shadow DOM with the anchors' original
navigation attributes.

## Fix

`js/app/packages/block-email/component/EmailMessageBody.tsx` applies `target="_blank"`
and `rel="noopener noreferrer"` to links in the HTML message container. Links open in a
new tab.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
