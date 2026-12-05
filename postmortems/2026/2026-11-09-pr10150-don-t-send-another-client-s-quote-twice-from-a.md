---
pr: 10150
title: "fix(email): don't send another client's quote twice from a draft"
date: 2026-11-09
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/draft-editor-html.test.ts"
  - "apps/web/src/features/email-compose/core/draft-editor-html.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email): don't send another client's quote twice from a draft

[#10150](https://github.com/macro-inc/macro/pull/10150), merged 2026-11-09.

## Symptom

Sending an imported reply draft could quote the thread twice, and the sent reply could fail to collapse to its new text.

## Root cause

The editor loaded provider quote markup into the body, then send appended a second quote because it found no local quote block.

## Fix

Recognize provider quote elements in `draft-editor-html.ts` and separate them from editable reply content. Keep the quote out of the sent Markdown body.

## How it was found

_not recorded_

## Prevention

Added provider draft quote cases in `email-compose/core/draft-editor-html.test.ts`.

## Prior art

None found.
