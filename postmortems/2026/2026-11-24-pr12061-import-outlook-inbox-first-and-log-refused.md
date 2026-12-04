---
pr: 12061
title: "fix(email): import Outlook Inbox first and log refused refreshes"
date: 2026-11-24
area: "email"
crates:
  - "authentication_service"
  - "email"
  - "fusionauth"
  - "outlook_emulator"
paths:
  - ".sqlx/query-256b62ade2a41de0cf53ab70a48327bd1726d695a3a2725e6f500da6fb49dc33.json"
  - ".sqlx/query-43fce12e5af573336a119d3864d3e764656f7f177af431a3cc3ef0d3305ab7d4.json"
  - ".sqlx/query-7906f4e08658874e95d1ec4591545bbd296a73e215e1412080e1443b3f54d874.json"
  - ".sqlx/query-f5184f2f538d62cd9ec28692c88c2eeb9f2c84c6018b3391a8d57fe3327ec4f0.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/progress.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/progress.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/claim_order.rs"
  - "crates/fusionauth/src/microsoft/runtime.rs"
  - "crates/fusionauth/src/microsoft/runtime/test.rs"
  - "crates/outlook_emulator/src/test/sign_in.rs"
  - "docs/runbooks/outlook-sync.md"
  - "infra/stacks/monitoring/monitors/outlook-sync.ts"
  - "services/authentication_service/src/domain/microsoft.rs"
  - "services/authentication_service/src/domain/microsoft/test.rs"
  - "services/authentication_service/src/outbound/microsoft.rs"
  - "services/authentication_service/src/outbound/microsoft/repository.rs"
  - "services/authentication_service/src/outbound/microsoft/repository/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): import Outlook Inbox first and log refused refreshes

[#12061](https://github.com/macro-inc/macro/pull/12061), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

A newly connected Outlook mailbox can show no Inbox mail for hours while its import runs:

- Graph lists mail folders alphabetically, and discovery created every folder's import round in that order, all due at the same moment. Archive and Deleted Items come before Inbox.
- An import keeps only two pages (200 messages) queued ahead of its reads. The rounds that read those pages are due again at once, and the rounds paced behind them are due 10 s later. So on every later trip the same folders take the import's pages, and the Inbox waits until they finish.
- Each trip waits for the shared folder line, which is now longer than the 5-minute head start import rounds get (#11653), so each page can wait many minutes.

Separately, a new grant whose first token refresh Microsoft refused was revoked with no record of why: the refusal's OAuth error and AADSTS code were dropped before anything was logged.

## Fix

1. **Inbox, then Sent, first.** When discovery creates a folder's stream, its first import round is due a couple of seconds early by role (`import_round_lead_seconds`): Inbox 2 s, Sent 1 s, every other folder now. The same order as the folder re-import's phases. Once the Inbox's round reads first, it stays ahead on every later trip, so a new import's Inbox finishes first and its Sent folder next.
2. **Why Microsoft refused.** `fusionauth`'s refresh keeps the HTTP status, Microsoft's OAuth `error` and the first of its `error_codes` (the AADSTS number) on `MicrosoftRuntimeError::ReauthorizationRequired` and the new `Refused` variant. It never keeps the `error_description`, which can quote the user's address. The sign-in service logs `microsoft refused a token refresh` with those fields. Each refresh it attempts opens a `microsoft.token.refresh` span with the grant id, generation, outcome and whether the grant was revoked, and a revocation logs `microsoft grant revoked after a refused refresh`.
3. **How long an import's next page waits.** The per-minute `outlook mailbox health` log adds `import_round_wait_seconds`: how long the mailbox's longest-due, unclaimed import round has waited for a claim. The monitoring stack turns it into a log metric and graphs it per mailbox on the Outlook sync dashboard.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
