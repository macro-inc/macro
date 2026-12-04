---
pr: 11438
title: "fix(email): connect a Gmail inbox a deleted account still holds without a 500"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - ".sqlx/query-1724731227ed85e5baf64d2998c94cff169fd0f01aa8230f3090ef9a1ae54db9.json"
  - ".sqlx/query-ecab95e8a775535ca3ae92845e43a24f0705a2a535dc19b261fb31fc1dfe0528.json"
  - ".sqlx/query-fda7c2421b62f86f895af14a1c64d36e1e4adc977aca1a39c18cd040a102b9c2.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox/connection/gmail.rs"
  - "crates/email/src/domain/mailbox/connection/ports.rs"
  - "crates/email/src/domain/mailbox/connection/test.rs"
  - "crates/email/src/domain/mailbox/connection/test/fixtures.rs"
  - "services/email_service/src/outbound/inbox_connection.rs"
  - "services/email_service/src/outbound/inbox_connection/links.rs"
  - "services/email_service/src/outbound/inbox_connection/test.rs"
  - "services/email_service/src/outbound/inbox_connection/transactions.rs"
severity: user-facing
source: backfilled
---

# fix(email): connect a Gmail inbox a deleted account still holds without a 500

[#11438](https://github.com/macro-inc/macro/pull/11438), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Deleting an account removes its profile at once and its inboxes later,
asynchronously. In between, connecting a Gmail inbox that account held found
its leftover link, offered "Share this inbox?", and the share failed with a 500
("Failed to add inbox") on every retry: the share path read the deleted owner's
organization with `fetch_one` and got `RowNotFound`.

A Gmail link whose disconnect or purge had started was also offered for
sharing, and the share succeeded: the user was told the inbox connected while
the link it attached to was being purged.

This is the Gmail half of #11412, which fixed the same cases on Outlook.

## Fix

A held Gmail link is *departing* when its removal has started or its owner's
account is gone (the deleted account's purge will remove it). The Gmail connect
path (`crates/email/src/domain/mailbox/connection/gmail.rs`) never attaches to
a departing link:

```
grant reconnect / delegate / share finds a departing link -> INBOX_BEING_REMOVED (coded 400)
share finds a live link                                    -> share prompt, then Promote (unchanged)
Promote finds the link departing under its row lock         -> INBOX_BEING_REMOVED
```

Outlook takes a deleted account's link over (#11412). Gmail can't do the
equivalent by connecting a second link beside the dying one: Gmail keeps one
push watch per mailbox, the old link's teardown stops it (with a cached token),
and pushes route to one link per address. A takeover would need new credential,
watch and history-cursor handling, so the connect waits for the purge and
succeeds once the old link is gone. `INBOX_BEING_REMOVED` and its app notice
("This inbox is still being removed. Try again in a few minutes.") come from
#11412.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
