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
source: backfilled
---

# fix(email): don't send another client's quote twice from a draft

[#10150](https://github.com/macro-inc/macro/pull/10150), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

A reply started in another mail client (Superhuman, Gmail web, Outlook) syncs into Macro as a draft. That draft carries the other client's copy of the quoted thread as ordinary markup. Opening it in the composer loaded the quote into the editor as body text. With no `.macro_quote` block present, sending then appended the composer's own quote too. As a result:

- The recipient got the thread quoted twice, with the sender's signature between the two copies.
- In Macro, the sent message never collapsed to just the reply. The thread view renders a Macro-sent message from its Markdown body, and that body now contained the inline quote.

The backend replyless parser already cuts these bodies correctly (for example, `attribution_sharing_an_element_with_the_reply_keeps_the_reply`). The duplication happens only in the composer.

## Fix

```
reopened reply draft
  ├─ has .macro_quote, or only editor md-quote blockquotes ─▶ seed full HTML (unchanged)
  └─ has a provider quote and no .macro_quote ──────────────▶ seed server body_replyless
                                                               └─ send appends one Macro quote
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/core/draft-editor-html.test.ts`

## Prior art

_not recorded_
