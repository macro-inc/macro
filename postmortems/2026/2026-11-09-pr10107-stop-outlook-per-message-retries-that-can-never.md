---
pr: 10107
title: "fix(email): stop Outlook per-message retries that can never succeed"
date: 2026-11-09
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "email_db_client"
paths:
  - ".sqlx/query-094d0bb92a52fd11b65ff460f08314c2f56f8fbfa34b54b879610cd7d95b0f4b.json"
  - ".sqlx/query-13543dc85a20d9a1d8dd5da31ce79f9673164d609e037ec6890077e3b0502014.json"
  - ".sqlx/query-2da2f01120e8f2da5e9fe8e4214a6eb40211ebfbbf8fac519e26e5842dfe0cbd.json"
  - ".sqlx/query-320513b1f3edf65cf0650b937090cc4fe1580a8d30a6e49bbf82031460426a74.json"
  - ".sqlx/query-351ed1b19c147e0e2215a1dfdac6bbee5d8f715be7b14e1831602138cd072491.json"
  - ".sqlx/query-35f8cc3293b988bd29a47138376602d26f9230deb416d89d09f70fce24be58d9.json"
  - ".sqlx/query-3e67bc7d6ef0f43fa49520c596e797c1da99973f7e661282e115e47d9c9668fc.json"
  - ".sqlx/query-427debf608befe45c569631d8dddeb2e6366008c4ba731ee9d2998021ff993fc.json"
  - ".sqlx/query-479aac83481b37e19968b0e136802b429f2cc0c7f4888c17e718155e69fe7f58.json"
  - ".sqlx/query-9441e666ed034cfba8e5b88bba2770b072a4a801f5ed9b977f897752a5d06c71.json"
  - ".sqlx/query-ab33d722ba50b7f2fd66908218fd73ad866ddf1fbee027c92caec6f4d3e848e7.json"
  - ".sqlx/query-c7dc3fa216c03b2c376089cb96015cb4df82b43fd28f43a7b61187fb57fd45cf.json"
  - ".sqlx/query-ce4ed5ff3c56960ec96956860c66a135ab7daed818c0d1b858783f0b28006c3f.json"
  - ".sqlx/query-f2586c1cabb5627a77fa6cb42258b1347700889ac049d791145c3e7b3f2ad267.json"
  - "Cargo.lock"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/progress.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/email_pg_repo/link.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/contacts.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/progress.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/Cargo.toml"
  - "crates/email_api_client/src/domain/models/provider.rs"
  - "crates/email_api_client/src/outbound/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/categories.rs"
  - "crates/email_api_client/src/outbound/outlook/contacts.rs"
  - "crates/email_api_client/src/outbound/outlook/drafts.rs"
  - "crates/email_api_client/src/outbound/outlook/invitations.rs"
  - "crates/email_api_client/src/outbound/outlook/messages.rs"
  - "crates/email_api_client/src/outbound/outlook/rules.rs"
  - "crates/email_api_client/src/outbound/outlook/sync.rs"
  - "crates/email_api_client/src/outbound/outlook/test.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
  - "crates/email_db_client/src/links/get.rs"
  - "docs/runbooks/outlook-sync.md"
  - "infra/stacks/monitoring/monitors/outlook-sync.ts"
severity: user-facing
source: backfilled
---

# fix(email): stop Outlook per-message retries that can never succeed

[#10107](https://github.com/macro-inc/macro/pull/10107), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Outlook per-message reconciliation retried messages that can never succeed, without any limit. In production one message was on attempt 4,363. Three failure kinds loop like this:

- Graph answers 500 on some invitations' `$value`. The calendar-part fetch was required, so the whole message failed and retried every 30 s.
- A Graph 403 (`ErrorAccessDenied`) on a single message was reported as `auth_required` and retried every 300 s, but the mailbox's grant was fine and the link was never flagged.
- "invalid Microsoft Graph response" (permanent) retried every 600 s and never said which field failed.

Together these cost about 7.7k useless Graph calls a day. An import row stuck in one of these loops also kept the import open and made resync report "already in progress".

Separately, a mailbox flagged `needs_reauth` was still claimed by every sync loop. Each of its folder streams asked authentication-service for a token every 300 s, which came to about 8k 401s a day for one mailbox.

## Fix

```
reconcile fails ──► message_retry(error, attempts)
  RateLimited / CredentialsUnavailable / AuthRequired ─► retry after its delay, attempt given back
  Permanent / Forbidden ─► 600 s; abandon on the 3rd attempt
  anything else ─► 30 s doubling to 30 min; abandon on the 50th (about a day)

abandoned row: available_at = 'infinity', attempts = 0
  claims never reach it (claim index bound is available_at <= now())
  any enqueue (Graph change, resync, reconnect) sets available_at = now() ─► revived
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
