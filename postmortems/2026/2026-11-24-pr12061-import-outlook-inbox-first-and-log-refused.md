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
source: enriched
---

# fix(email): import Outlook Inbox first and log refused refreshes

[#12061](https://github.com/macro-inc/macro/pull/12061), merged 2026-11-24.

## Symptom

A newly connected Outlook mailbox could show no Inbox mail for hours. An initial refresh refusal could also revoke a grant without retaining the provider's reason.

## Root cause

Folder discovery created equally due import rounds in alphabetical order, causing other folders to repeatedly take the limited page slots. The refresh failure mapping discarded provider classification details.

## Fix

The mailbox import gives Inbox and Sent earlier initial due times through `import_round_lead_seconds`. The Microsoft refresh path preserves structured status and refusal codes for diagnosis.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/mailbox_pg/test/claim_order.rs` and `progress/test.rs` cover import priority. `crates/fusionauth/src/microsoft/runtime/test.rs` and the authentication repository tests cover refusal handling.

## Prior art

- [#11366](https://github.com/macro-inc/macro/pull/11366): Addressed visibility of new Outlook mail while folder import runs.
