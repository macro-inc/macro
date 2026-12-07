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
source: enriched
---

# fix(email-compose): reopen forwards as forwards and swap quoted threads on kind change

[#8798](https://github.com/macro-inc/macro/pull/8798), merged 2026-10-30.

## Symptom

Switching Reply and Forward could send the previous mode's quote. A restored forward could reopen as a reply and lose its recipients on switching back.

## Root cause

Drafts did not persist a reply kind, and the composer did not replace appended thread content when the kind changed.

## Fix

`reply-type.ts` detects the forwarded header outside quoted content. `reply-composer.ts` restores the kind for loaded drafts and Undo, and swaps the appended quote only when the user changes the kind.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts` covers restoration and quote switching. `rejected-draft-inbox-switch.test.ts` covers inbox switching for rejected drafts.

## Prior art

None found.
