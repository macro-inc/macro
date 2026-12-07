---
pr: 11283
title: "fix(email): move reported Gmail spam out of the inbox and back"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "email_e2e"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/tests/email-e2e/journey-triage.spec.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/ways-list2-restore.spec.ts"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/inbound/toolset/update_thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo/test/folders.rs"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/coverage/functions.toml"
  - "crates/email_e2e/coverage/proofs.tsv"
  - "crates/email_e2e/tests/ai_tools.rs"
  - "crates/email_e2e/tests/journey_organise.rs"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): move reported Gmail spam out of the inbox and back

[#11283](https://github.com/macro-inc/macro/pull/11283), merged 2026-11-18.

## Symptom

Gmail threads reported as spam could stay in Inbox. Restoring a spam thread could leave it archived.

## Root cause

Report spam and Not spam changed only `SPAM`, while inbox membership depends on `INBOX`. The agent label tool used the same bare label path.

## Fix

Use `set_gmail_thread_junk` to update both labels in the folder action. Route the agent tool's spam changes through that behavior.

## How it was found

Browser and backend inbox membership assertions reproduced both halves.

## Prevention

Cover Gmail junk behavior in `journey-triage.spec.ts`, `ways-list2-restore.spec.ts`, and `crates/email_e2e/tests/journey_organise.rs` and `ai_tools.rs`.

## Prior art

None found.
