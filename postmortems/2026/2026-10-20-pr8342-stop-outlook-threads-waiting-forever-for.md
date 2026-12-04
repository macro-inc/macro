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
source: backfilled
---

# fix(email): stop outlook threads waiting forever for confirmation

[#8342](https://github.com/macro-inc/macro/pull/8342), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

After the Outlook support in #7461, threads opened with "Mark as read: Waiting for mailbox confirmation" under the breadcrumb, and the notice never cleared. OAuth scopes were ruled out: a grant without `Mail.ReadWrite` is never stored, and a 403 shows "Could not apply", not "Waiting".

Four things combined to cause it:

- **Reconnect stranded commands.** Reconnecting an inbox bumps `sync_generation`. It then cancelled queued organization commands and marked in-flight ones `unknown`. The worker only claims `pending` or `running` commands in the current generation, so nothing ever ran an `unknown` command again.
- **The read model called them pending.** `operations()` reported every status except succeeded, failed, and cancelled as pending, and ignored the generation. Stranded commands therefore read as "Waiting" until a newer command of the same kind replaced them.
- **Every open queued a mark-as-read.** Opening a thread queued a read command for every message, including ones already read. Each was a link-locked write plus a Graph read per message that changed nothing, and each could be stranded the same way.
- **The notice announced an implicit action.** It presented the automatic mark-as-read as a pending user change.

## Fix

```
reconnect, before:  pending -> cancelled, running/confirming -> unknown (never claimed again)
reconnect, after:   pending/running/confirming -> pending, same command in the new generation
                    (lease cleared, pending overlay kept)
```

Detach (`rebind_work`) and this reconnect block already rebind drafts the same way. Both rebinds now reset every unfinished command to `pending`. Claims skip `confirming`, but a `confirming` command still blocks later commands on the same messages, so keeping that status would stall the thread. Resuming is safe for two reasons:

- organization commands are desired-state and read Graph before every write;
- sends live in `email_mailbox_drafts`, not in this table.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/email-thread-operations.test.tsx`
- `apps/web/src/features/email-thread/tests/fixtures.ts`

## Prior art

_not recorded_
