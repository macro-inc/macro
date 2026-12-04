---
pr: 8402
title: "fix(email): hide routine Outlook draft and send status"
date: 2026-10-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/outlook-recovery.browser.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-message/core/message-operation.ts"
  - "apps/web/src/features/email-message/views/message-operation-recovery.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "docs/agent-guide/email.md"
  - "docs/design/outlook-email-support.md"
severity: user-facing
source: backfilled
---

# fix(email): hide routine Outlook draft and send status

[#8402](https://github.com/macro-inc/macro/pull/8402), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Outlook inboxes show progress text from the draft and message operation status that Gmail never shows: "Synchronizing draft…" in the composer, "Sent copy confirmed" under a sent message, and four siblings ("Draft synchronized", "Submitting email…", "Confirming delivery…", "Draft deleted"). Teo asked for the Outlook UI to match Gmail.

Gmail has no UI for failures that happen after the request is accepted. A failed Gmail send is retried by the delivery worker, and Gmail only shows the synchronous toasts ("Failed to send email", "Failed to save draft"). Outlook's asynchronous outcomes (a rejected send, an unconfirmed delivery, a mailbox conflict, revoked access) therefore have nowhere else to go, so they stay in the existing card.

## Fix

- `operationDescription` (`email-message/core/message-operation.ts`) returns no text for `PENDING`, `SYNCHRONIZED`, `SUBMITTING`, `CONFIRMING`, `SENT` and `DELETED`. Conflict, uncertain, failed, cancelled (access revoked), accepting-remote and inbox-move texts are unchanged.
- `MessageOperationRecovery` renders only when one of these applies:
  - a description exists;
  - the "Reload draft" prompt is ready;
  - a confirmation is open;
  - one of its own actions failed, so that error stays visible even if the operation settles at the same moment.
- The thread view no longer mounts the operation source for messages whose hydrated operation is already `SENT` or `DELETED`. Those states are final, and the label was the only consumer of that fetch.
- Both composers show an in-flight resend (`SUBMITTING`/`CONFIRMING`, reached after "Retry send") the way a Gmail send looks: the pending send button and a "Sending…" reason. Without this, the editor would stay locked with no explanation once the card text was gone.
- The 5 s polling in `createMessageOperationSource` stays, for three reasons:
  - send and edit gating (`operationBlocksSending`/`operationBlocksEditing`) reads the live state;
  - polling is the only way a later rejection or conflict reaches an open composer or thread;
  - it drives the thread refresh after "Use mailbox version".
- The Outlook recovery browser test drops its "Confirming delivery" assertion, since that label no longer renders. Per Teo, no new tests are added.
- `docs/agent-guide/email.md` and `docs/design/outlook-email-support.md` describe the quiet behavior.

Before and after the change, in the Outlook recovery browser fixture, which uses the production recovery card. After confirming "Retry send":

[Before: Confirming delivery card](https://cursor.com/agents/bc-554b27f7-68e1-5049-9be1-6de18afbd106/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore-2-after-retry-confirming.png)
[After: no card](https://cursor.com/agents/bc-554b27f7-68e1-5049-9be1-6de18afbd106/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-2-after-retry-confirming.png)

After reloading the mailbox version:

[Before: Draft synchronized card](https://cursor.com/agents/bc-554b27f7-68e1-5049-9be1-6de18afbd106/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore-4-after-reload-synchronized.png)
[After: no card](https://cursor.com/agents/bc-554b27f7-68e1-5049-9be1-6de18afbd106/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-4-after-reload-synchronized.png)

Failures still show, unchanged:

[Uncertain delivery card still shown](https://cursor.com/agents/bc-554b27f7-68e1-5049-9be1-6de18afbd106/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-1-uncertain-send.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/outlook-recovery.browser.e2e.ts`

## Prior art

_not recorded_
