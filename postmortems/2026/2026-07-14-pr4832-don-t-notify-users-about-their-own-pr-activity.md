---
pr: 4832
title: "fix(github): don't notify users about their own PR activity"
date: 2026-07-14
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/domain/service/sync/notify_pr.rs"
  - "crates/github/src/domain/service/sync/notify_pr_activity.rs"
  - "crates/github/src/domain/service/sync/notify_pr_checks.rs"
  - "crates/github/src/domain/service/sync/test.rs"
severity: user-facing
source: backfilled
---

# fix(github): don't notify users about their own PR activity

[#4832](https://github.com/macro-inc/macro/pull/4832), merged 2026-07-14.

## Symptom

When you open, merge, comment on, or review a PR, you can receive a notification for your own activity in the GitHub soup view.

GitHub PR notifications relied entirely on the notification service's `IsSender` exclusion to keep the actor out of the recipient set. That exclusion only knows the single attributed `sender_id` — but `github_links` allows several Macro users per GitHub account (since the `20260630200839_allow_multiple_users_per_github_link` migration), and the sender lookup picks the attributed user via `.first()` on an un-`ORDER BY`ed query. So which linked user got excluded was nondeterministic, and the others received notifications for their own actions.

## Root cause

_not recorded_

## Fix

Resolve the webhook actor to **every** Macro user linked to their GitHub account and subtract them all from the recipient set centrally in `send_github_notification`, skipping the send when nobody else remains. This covers all six GitHub PR notification types (status changes, check runs, review requests, comments, mentions, reviews).

- New `NotificationSender` struct in the `github` crate's sync domain service: the attributed `sender_id` (first mapped user, unchanged semantics) plus `actor_user_ids` (all linked users).
- The downstream `IsSender` filter in the notification service remains as a backstop.
- No inbound/outbound adapter or schema changes; identity mapping is read through the existing `GithubSyncRepo` port.

## How it was found

_not recorded_

## Prevention

- New regression test: when a GitHub account is linked to two Macro users, both are excluded while other participants are still notified.
- New test: an event whose only participant is the actor sends no notification at all.
- Updated three tests that asserted the old behavior — two of them asserted notifications whose only recipient was the actor, which the notification service would have discarded downstream anyway.

`cargo test -p github`: 216 passed. Note this prevents new self-notifications; anything already stored will still render until done.

## Prior art

_not recorded_
