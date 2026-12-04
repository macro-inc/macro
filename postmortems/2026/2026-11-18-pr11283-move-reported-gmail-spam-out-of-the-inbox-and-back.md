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
source: backfilled
---

# fix(email): move reported Gmail spam out of the inbox and back

[#11283](https://github.com/macro-inc/macro/pull/11283), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

On a Gmail inbox, Report spam and Not spam only toggled the `SPAM` label. Gmail's own buttons move the conversation between the inbox and Spam, and Macro's inbox lists a thread whose messages carry `INBOX` (`inbox_visible`), so:

- a thread reported as spam in Macro kept `INBOX` and stayed in Macro's inbox;
- mail that Gmail filed as spam arrives without `INBOX`, so Not spam took `SPAM` off and left it archived: it never came back to the inbox, at Gmail or in Macro.

The assistant's `UpdateThreadLabels` tool had the same gap: on Gmail it wrote `SPAM` as a bare label, while on Outlook it already went through the Junk mailbox action. Outlook was right on both paths, because it moves the message to the Junk Email folder and back to Inbox.

The browser tests for Not spam on Gmail (the selection toolbar's and the row's) failed at their inbox assertion in 96 of 96 runs on `main` and pass in 96 of 96 with this change. The backend scenario that reports a Gmail thread as spam failed at its "not in the inbox view" assertion on `main` and passes in 96 of 96 runs now.

## Fix

A Gmail `Junk` action is two thread label writes through the existing staged path (`update_thread_labels_with_actor` and `set_thread_inbox`), ordered so that a write that fails to queue leaves the thread somewhere the user sees it and can try again:

```
Report spam (junk=true)                 Not spam (junk=false)
1. +SPAM on the thread                  1. +INBOX, only if received mail is in Spam
2. -INBOX, only if a message has it     2. -SPAM on the thread
```

If step 2 fails to queue, Report spam leaves the thread under Spam and in the inbox, and Not spam leaves it in the inbox and under Spam; the request fails and the action can be repeated. Not spam on a thread with no received mail in Spam adds nothing, so an archived thread stays archived and the user's own sent mail only leaves Spam. Unlike Move to inbox, that includes a note addressed to themselves.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/journey-triage.spec.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/ways-list2-restore.spec.ts`
- `crates/email_e2e/tests/ai_tools.rs`
- `crates/email_e2e/tests/journey_organise.rs`

## Prior art

_not recorded_
