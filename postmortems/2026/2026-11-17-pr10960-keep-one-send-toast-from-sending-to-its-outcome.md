---
pr: 10960
title: "fix(email-compose): keep one send toast from sending to its outcome"
date: 2026-11-17
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/queued-send-notice.ts"
  - "apps/web/src/features/email-compose/primitives/send-outcome.test.ts"
  - "apps/web/src/features/email-compose/tests/notices.ts"
  - "apps/web/src/lib/core/component/Toast/Toast.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/core/component/Toast/toast.css"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): keep one send toast from sending to its outcome

[#10960](https://github.com/macro-inc/macro/pull/10960), merged 2026-11-17.

## Symptom

An email send's progress toast could disappear and reappear several times before its outcome.

## Root cause

The queued send notice dismissed and reopened a toast for successive updates rather than retaining a toast ID.

## Fix

Update an existing toast in place from `queued-send-notice.ts` using the replacement support in `Toast.tsx`. Retain undo and update the same notice to the final result when it remains open.

## How it was found

_not recorded_

## Prevention

`email-compose/primitives/send-outcome.test.ts` covers send notice progression, and `Toast/Toast.test.tsx` covers in-place replacement and dismissal.

## Prior art

- [#8802](https://github.com/macro-inc/macro/pull/8802): Introduced following queued sends through their final result.
