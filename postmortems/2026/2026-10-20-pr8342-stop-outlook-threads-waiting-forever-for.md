---
pr: 8342
title: "fix(email): stop outlook threads waiting forever for confirmation"
date: 2026-10-20
area: "email"
crates:
  - "email"
  - "email_service"
  - "web"
paths:
  - ".sqlx/query-0779189cec96a9f6a3adfd6a010a4ba7e13408eb8344529cae5c9fbab1de247b.json"
  - ".sqlx/query-1563aedb723ca0ec27aaec850d63eaa5293f7855835eb8ebee59d5f81effa665.json"
  - ".sqlx/query-37041c5ce8c950a68297aae7d49ec61e27f1911a7dc53b48031e38be7e555037.json"
  - ".sqlx/query-4193edaca3374e8931ef63bcfbabe9cd2e6e47bfba664bd1b561b902fff623c2.json"
  - ".sqlx/query-53f70d68cec00285a797a89b97b4313ab8e251fed30d3faab333dcbd63d43ba2.json"
  - ".sqlx/query-5665dc1ed27f81e4d4ef50769814bc9393492cae26380b1d68ecae5346e4a9b5.json"
  - ".sqlx/query-8a9e06a11ca9c0ef914e140cfccd0f63471101cd1694a267f5ad0cebdb1fbe9a.json"
  - ".sqlx/query-9dce8d3e5ade510092a4179c9794b3a926d39ae266877ece6fe2efa18fde2341.json"
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/context/email-thread-view-context.tsx"
  - "apps/web/src/features/email-thread/email-thread-operations.test.tsx"
  - "apps/web/src/features/email-thread/email-thread-operations.tsx"
  - "apps/web/src/features/email-thread/email-thread.tsx"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/tests/fixtures.ts"
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/src/features/email-thread/views/email-thread.tsx"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/models/mailbox_action.rs"
  - "crates/email/src/outbound/email_pg_repo/mailbox_action.rs"
  - "crates/email/src/outbound/mailbox_pg/commands/test.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle/test.rs"
  - "docs/agent-guide/email.md"
  - "services/email_service/src/outbound/mailbox_init.rs"
  - "services/email_service/src/outbound/mailbox_init/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop outlook threads waiting forever for confirmation

[#8342](https://github.com/macro-inc/macro/pull/8342), merged 2026-10-20.

## Symptom

Outlook threads could show “Mark as read: Waiting for mailbox confirmation” indefinitely.

## Root cause

Reconnect could strand commands in an old generation or an unclaimable status. `operations()` reported them as pending, and opening a thread queued commands even for already-read messages.

## Fix

`mailbox_init.rs` and `mailbox_pg/lifecycle.rs` rebind unfinished work to the new generation as pending. The read model limits results to current-generation commands, targets only messages needing a read-state change, and distinguishes automatic from explicit read feedback in the thread UI.

## How it was found

_not recorded_

## Prevention

`services/email_service/src/outbound/mailbox_init/test.rs` and `crates/email/src/outbound/mailbox_pg/lifecycle/test.rs` cover rebinding. `apps/web/src/features/email-thread/email-thread-operations.test.tsx` covers feedback for read operations.

## Prior art

- [#7461](https://github.com/macro-inc/macro/pull/7461): introduced the Outlook support where the waiting notice appeared.
