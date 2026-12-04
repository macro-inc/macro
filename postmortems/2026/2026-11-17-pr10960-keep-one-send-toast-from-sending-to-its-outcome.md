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
source: backfilled
---

# fix(email-compose): keep one send toast from sending to its outcome

[#10960](https://github.com/macro-inc/macro/pull/10960), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Sending an email made its "Sending…" toast leave and come back several times
([task](https://macro.com/app/task/01a1cb95-fb6b-7b2f-aea5-967ef1ebbd50)).
`announceQueuedSend`, which both the reply and new-message composers use,
dismissed its toast and opened a new one at every send-progress step:

```
before                                  after
submit    open  A "Sending…" [Undo]     open   A "Sending…" [Undo]  (stays)
accepted  close A, open B (identical)   -
deadline  B expires: nothing on screen  update A "Sending…"
SENDING   -                             -
sent      open  C "Email sent"          update A "Email sent"  (4.5 s)
```

If acceptance took longer than 4.5 s, A had already expired before B appeared.
Polling (#10638) does not re-create toasts: `watchEmailSendProgress` already
drops repeated states.

## Fix

The shared toast API gains `replace: <id>`: while that toast is open, the new
call changes its content and keeps its id; otherwise it opens a new toast.
Kobalte's close timer does not follow a change to `persistent`, so a change of
timing (persistent "Sending…" to timed "Email sent") remounts the toast's frame
without the entrance animation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/send-outcome.test.ts`
- `apps/web/src/features/email-compose/tests/notices.ts`
- `apps/web/src/lib/core/component/Toast/Toast.test.tsx`

## Prior art

_not recorded_
