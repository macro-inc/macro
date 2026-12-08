---
pr: 4343
title: "fix(email): don't fail link teardown when FA IdP unlink fails"
date: 2026-06-25
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/pubsub/link_manager/process.rs"
severity: user-facing
source: enriched
---

# fix(email): don't fail link teardown when FA IdP unlink fails

[#4343](https://github.com/macro-inc/macro/pull/4343), merged 2026-06-25.

## Symptom

Email link teardown could retry indefinitely and leave the email link in the database
after the authentication account was removed.

## Root cause

In `handle_delete`, failure to unlink the identity provider propagated via `?` and
aborted cleanup. Removing an already absent account's provider link could fail
permanently.

## Fix

`rust/cloud-storage/email_service/src/pubsub/link_manager/process.rs` warns when
provider unlinking fails and continues the teardown. Subsequent cleanup no longer
depends on the provider link still existing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3814](https://github.com/macro-inc/macro/pull/3814): Also corrects identity-provider unlinking during email link teardown.
