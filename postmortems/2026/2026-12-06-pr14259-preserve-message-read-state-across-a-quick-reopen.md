---
pr: 14259
title: "fix(email): preserve message read state across a quick reopen"
date: 2026-12-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.tsx"
  - "apps/web/src/features/notifications/components/NotificationReadMarker.tsx"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-email-read-state.ts"
  - "apps/web/tests/email-e2e/thread-open.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): preserve message read state across a quick reopen

[#14259](https://github.com/macro-inc/macro/pull/14259).

## Symptom

A recently read thread could reopen with earlier messages expanded. The link test failed at the folded-state check in 22 recorded attempts across 17 main runs.

## Root cause

The detail view initialized its layout from cached unread message flags when reopened before the preceding mark-read response reached the cache. Once initialized, the view kept its opening layout steady even when the network supplied read flags.

## Fix

Include the unread messages already shown by the detail view in its durable optimistic mark-read write. A cold deep link waits for the local cache owner to establish the write generation. The view keeps its opening expansion, and a later visit can read the pending flags from the cache. A row that starts opening an unread thread still predicts only the thread flag. If the write rolls back, the restored unread flags can expand the default cards while explicit choices stay in effect.

## How it was found

The traces for [47511219488](https://github.com/macro-inc/macro/actions/runs/47511219488), [47551855988](https://github.com/macro-inc/macro/actions/runs/47551855988), and [47584956239](https://github.com/macro-inc/macro/actions/runs/47584956239) show the reopened detail receiving read flags for messages that stayed expanded.

## Prevention

`thread-open.spec.ts` commits the first mark-read write while withholding its response and delays the replay through the reopen. It checks the initial unread expansion, the folded reopen, and the targeted expansion from a message link. Both providers passed 20 repeats without retries, the full spec passed 14 cases, and 113 affected unit tests passed. The main bundle ran the final browser test twice without reproducing the fault. Holding the detail refresh as well reproduced the original folding assertion on both providers.

## Prior art

[#13207](https://github.com/macro-inc/macro/pull/13207) kept an open view steady and added message read flags to the server response. [#13300](https://github.com/macro-inc/macro/pull/13300) handled new mail becoming visible in an already open view.
