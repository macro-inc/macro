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
source: backfilled
---

# fix(email): Show plaintext drafts

[#1792](https://github.com/macro-inc/macro/pull/1792), merged 2026-03-05.

## Symptom

Plaintext-only email drafts (e.g., AI-generated drafts) were not rendering in the compose editor. The code previously required `body_html_sanitized` to be present, silently discarding drafts that only had `body_text`. AI will be generating drafts with `body_text` so we need to be able to display them.

## Root cause

_not recorded_

## Fix

Added a fallback in both `Compose.tsx` and `EmailInput.tsx`: if `body_html_sanitized` is not available, convert `body_text` to HTML using a new `plainTextToHtml` utility.

The utility produces HTML that matches the editor's native DOM structure (`<span style="white-space: pre-wrap;">` + `<br>`) so that drafts are editable without round-tripping issues.

No Markdown or inline formatting is applied — plain text is rendered literally. This avoids false positives on content like scope names (`gmail.settings_basic`) or math expressions (`3 * 5`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/block-email/util/plainTextToHtml.test.ts`

## Prior art

_not recorded_
