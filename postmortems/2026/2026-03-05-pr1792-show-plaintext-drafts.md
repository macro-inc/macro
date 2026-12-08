---
pr: 1792
title: "fix(email): Show plaintext drafts"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/util/plainTextToHtml.test.ts"
  - "js/app/packages/block-email/util/plainTextToHtml.ts"
  - "js/app/vitest.config.ts"
severity: user-facing
source: enriched
---

# fix(email): Show plaintext drafts

[#1792](https://github.com/macro-inc/macro/pull/1792), merged 2026-03-05.

## Symptom

Plaintext-only drafts opened with an empty email editor.

## Root cause

`EmailCompose` and `EmailInput` required `body_html_sanitized` and skipped drafts that only had `body_text`.

## Fix

`Compose.tsx` and `EmailInput.tsx` use `plainTextToHtml` when sanitized HTML is absent. The utility escapes the text and preserves spaces and line breaks in editable HTML.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
