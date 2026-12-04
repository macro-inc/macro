---
pr: 4343
title: "fix(email): don't fail link teardown when FA IdP unlink fails"
date: 2026-06-25
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/pubsub/link_manager/process.rs"
severity: user-facing
source: backfilled
---

# fix(email): don't fail link teardown when FA IdP unlink fails

[#4343](https://github.com/macro-inc/macro/pull/4343), merged 2026-06-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the email link teardown path (`link_manager/process.rs`), removing the Google/Gmail FusionAuth IdP link was a hard requirement — a failure propagated via `?`, failing the message and causing it to be retried.

But the FusionAuth user may legitimately already be gone (e.g. the account was deleted before we get around to deleting their email link). In that case `remove_link` errors permanently, and the message retries forever while the `email_links` row never gets cleaned up.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
