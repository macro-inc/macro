---
pr: 11321
title: "fix(email): leave messages deleted at Outlook out of their thread"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "web"
paths:
  - ".sqlx/query-2fc50b95d8c8eb0447d4a1285c9b90b4042d92545bde3c899169c1b21bf761c4.json"
  - ".sqlx/query-3663b97b84bf072aaf7d59d5a80d11d7be41bebfba41bed25fb73565737da56e.json"
  - ".sqlx/query-65534e2c228491519d074a22ad62454a831e54f54cd77a582dc1f8d386103706.json"
  - ".sqlx/query-deb6a2dcd44c1eaaf0954518a9899217c8edb68802d09abb4e143cbfd635c40f.json"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/sync-provider.spec.ts"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer/test.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email_db_client/src/messages/get_parsed.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/email_db_client/src/user_history/test.rs"
  - "docs/design/outlook-email-support.md"
severity: user-facing
source: backfilled
---

# fix(email): leave messages deleted at Outlook out of their thread

[#11321](https://github.com/macro-inc/macro/pull/11321), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

On an Outlook inbox, a message deleted at the provider stayed in its
thread in the app. When Outlook stops returning a message, the mailbox
ingest keeps the row as a recoverable tombstone (`provider_missing` in
`email_messages.mailbox_state`) rather than deleting it, as the Outlook
design says. Thread metadata, previews and preview views already skip
those rows through `email_message_mailbox_facts.is_present`, but the
thread reads skipped them only for drafts (the discarded-draft case), so
a received or sent message deleted at Outlook went on showing. Gmail
deletes the row, so only Outlook was affected. The browser test for it
(F-020 on Outlook) was kept as a known bug and fails every run on main.

## Fix

```
Outlook no longer has message M
  -> MailboxIngest::absent: M.mailbox_state.provider_missing = true
     (row kept as a tombstone; thread metadata recomputed without M)

thread page / parsed thread page / search summary
  before: NOT (is_draft AND provider_missing)   -> M (not a draft) shown
  after:  NOT provider_missing                  -> M left out
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/sync-provider.spec.ts`

## Prior art

_not recorded_
