---
pr: 2021
title: "fix(email): open links in new tab instead of navigating current tab"
date: 2026-03-18
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
severity: user-facing
source: backfilled
---

# fix(email): open links in new tab instead of navigating current tab

[#2021](https://github.com/macro-inc/macro/pull/2021), merged 2026-03-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add `target="_blank"` and `rel="noopener noreferrer"` to all anchor elements in Shadow DOM rendered email HTML
- Clicking links in email messages now opens them in a new browser tab instead of navigating the current tab
- The StaticMarkdown render paths (body_macro and plaintext) already handle this via the Lexical links plugin; this fixes the HTML/Shadow DOM path

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
