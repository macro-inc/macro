---
pr: 11449
title: "fix(email): remove inboxes whose owner's account is gone"
date: 2026-11-19
area: "email"
crates:
  - "authentication_service"
  - "email_refresh_handler"
paths:
  - ".sqlx/query-ad83af5ac9e9f31185cc1a862ebde13617253ca60a6b443d38ef0269c2e39244.json"
  - "services/authentication_service/src/api/webhooks/user/delete_user_webhook.rs"
  - "services/email_refresh_handler/AGENTS.md"
  - "services/email_refresh_handler/src/domain/ports.rs"
  - "services/email_refresh_handler/src/domain/service.rs"
  - "services/email_refresh_handler/src/domain/service/test.rs"
  - "services/email_refresh_handler/src/outbound/postgres.rs"
  - "services/email_refresh_handler/src/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): remove inboxes whose owner's account is gone

[#11449](https://github.com/macro-inc/macro/pull/11449), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Deleting an account removes its inboxes through one message, the link
manager's `DeleteUser`, which the authentication service enqueues from
FusionAuth's `user.delete.complete` webhook. Two ways it can miss an inbox,
leaving it connected for good, owned by an account that no longer exists:

- The enqueue runs in a spawned task whose failure is only logged. FusionAuth
  never redelivers this event (it is non-transactional; a failed delivery is
  reported once and dropped, which production logs confirm), and the account
  rows are deleted either way, so nothing ever retries it.
- `DeleteUser` finds the account's inboxes by credential holder
  (`email_links.fusionauth_user_id`), so an inbox the account owned while
  another account held its credentials is never found.

A leftover Gmail inbox now also blocks its address: #11438 answers "still being
removed" to anyone connecting a Gmail inbox whose owner's account is gone.

## Fix

The hourly refresh cron (`email_refresh_handler`), which already queues link
maintenance, also sweeps for inboxes whose owner's `"User"` row is gone and
whose removal has not started, and queues the existing removal for each:

```
email_links whose owner "User" row is gone, removal not started (<= 100 per run)
  -> LinkManagerMessage::DeleteLink { reason: UserDeleted }
  -> email_service link manager: disconnect, then purge (as for any removed inbox)
```

Every live inbox's owner is a `"User"` row: a person's or agent's account, or
the account minted for a promoted shared mailbox, whose row is deleted only
after its link. So the predicate cannot match an inbox someone still owns. A
queued inbox drops out of the next run as soon as its removal starts.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
