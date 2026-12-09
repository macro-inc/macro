---
pr: 6074
title: "fix(email): keep selected signature text when pasting a URL"
date: 2026-08-31
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/SignatureEditor.tsx"
  - "apps/web/src/features/settings/pastedHyperlinkHref.test.ts"
  - "apps/web/src/features/settings/pastedHyperlinkHref.ts"
severity: user-facing
source: enriched
---

# fix(email): keep selected signature text when pasting a URL

[#6074](https://github.com/macro-inc/macro/pull/6074), merged 2026-08-31.

## Symptom

Pasting a URL over selected signature text replaced the words with the URL.

## Root cause

The signature editor let Quill's normal paste replace the selected range.

## Fix

Capture the paste in `SignatureEditor.tsx` and apply the link format to the existing text when `pastedHyperlinkHref` accepts one HTTP or HTTPS URL. Other pastes use the existing path.

## How it was found

_not recorded_

## Prevention

Added URL and selection cases in `settings/pastedHyperlinkHref.test.ts`.

## Prior art

- [#5934](https://github.com/macro-inc/macro/pull/5934): Earlier PR with the same signature paste change.
