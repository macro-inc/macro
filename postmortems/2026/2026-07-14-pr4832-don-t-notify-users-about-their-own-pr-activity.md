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
source: enriched
---

# fix(github): don't notify users about their own PR activity

[#4832](https://github.com/macro-inc/macro/pull/4832), merged 2026-07-14.

## Symptom

A user could receive notifications for their own pull request activity when multiple app users shared the same GitHub link.

## Root cause

`notify_pr.rs` resolved the actor to a single attributed sender. The downstream `IsSender` check only excluded that one user.

## Fix

`notification_sender` resolves all linked user IDs while retaining a single attributed sender. `send_github_notification` removes every linked actor from the recipients and skips delivery if none remain.

## How it was found

A report described receiving notifications for one's own pull request activity.

## Prevention

`crates/github/src/domain/service/sync/test.rs` checks that all linked actors are excluded and that an actor-only recipient list sends nothing.

## Prior art

None found.
