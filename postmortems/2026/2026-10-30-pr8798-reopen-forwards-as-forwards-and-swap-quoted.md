---
pr: 8798
title: "fix(email-compose): reopen forwards as forwards and swap quoted threads on kind change"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/reply-type.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-form-state.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/features/email-compose/primitives/rejected-draft-inbox-switch.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-message/core/message-operation.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): reopen forwards as forwards and swap quoted threads on kind change

[#8798](https://github.com/macro-inc/macro/pull/8798), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Switching one message's reply composer between Reply and Forward left the other kind's quoted thread in the body. After a forward failed, the reply sent from the same composer still carried the forwarded message, on Gmail and Outlook. A reply showing its quoted text, switched to Forward, sent the reply quote instead of the forwarded message.

A saved forward reopened from its thread, its local copy, or Undo came back as a reply. The envelope read "Replying to", the placeholder read "Reply — @mention…", and clicking Forward cleared its recipients so Send failed. Collapsed quoted or forwarded content sat behind an unlabelled "…" button. A forward saved with its forwarded message hidden reopened as a reply.

## Fix

Drafts store no reply kind, so the composer reads it from the body that the editor loads. A body whose text outside any blockquote has the forwarded-message header is a forward. A header inside a blockquote belongs to the quoted message.

```
body loaded (thread draft | local copy | undo snapshot)
  │ forwardsMessage(html)
  ▼
replyType ──change──▶ appendedThreadKind(editor)
                      other kind? remove it, append this kind's thread
```

The swap runs only on a kind change after the first run, so a loaded body is never stripped on mount.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/rejected-draft-inbox-switch.test.ts`
- `apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts`
- `apps/web/src/features/email-compose/tests/reply.ts`

## Prior art

_not recorded_
