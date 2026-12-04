---
pr: 7887
title: "fix(email): log contacts listing failures at warn"
date: 2026-10-11
area: "email"
crates:
  - "email_api_client"
  - "gmail_client"
paths:
  - "crates/email_api_client/src/domain/service/contacts.rs"
  - "crates/gmail_client/src/contacts.rs"
  - "crates/gmail_client/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(email): log contacts listing failures at warn

[#7887](https://github.com/macro-inc/macro/pull/7887), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

The issue was triaged as "EXPIRED_SYNC_TOKEN mapped to Forbidden, sync never recovers", but that is not what happens:

- `map_contacts_error` (`crates/email_api_client/src/outbound/gmail.rs`) maps 400 + `EXPIRED_SYNC_TOKEN` to `OutdatedCursor`.
- `list_contacts_with_expiry_recovery` (`services/email_service/src/util/sync_contacts.rs`) retries without the sync token.
- The `email provider operation is forbidden` lines come from the scope 403s, which are a separate set of links.

What remains is ERROR-level noise from `instrument(err)` on recoverable failures.

## Fix

Expired People API sync tokens are already handled correctly: they map to `EmailApiError::OutdatedCursor`, and the contacts sync recovers with a full resync. The problem is logging. Each recovered expiry still writes **three ERROR events**, because `#[tracing::instrument(err)]` sits on every layer of the contacts listing path.

This PR changes those instrument attributes to `err(level = "warn")`. Behavior and error mapping are unchanged.

## How it was found

_not recorded_

## Prevention

- **Earlier tests:** an earlier revision of this PR ran the People API's real expired-token 400 through the Gmail adapter. On `main` it mapped to `OutdatedCursor` and logged 4 ERROR events across the two `gmail_client` layers. With this change it logged 4 WARN events and no ERROR events. Those tests were removed in review.
- **Tests:** `cargo test -p gmail_client -p email_api_client --all-features` passes: 78/78 and 42/42.
- **Lint:** `cargo clippy --all-features -p gmail_client -p email_api_client -- -D warnings -D clippy::disallowed_methods` (the CI invocation) is clean.
- **Docs:** `RUSTDOCFLAGS=-Dwarnings cargo doc -p gmail_client -p email_api_client --no-deps` is clean.
- **Checks:** `just check` passes.
- **Merging with #7891** (`fix/gmail-rate-limit-logs`): `git merge-tree` is conflict-free in both orders and gives the same tree either way. The merged tree builds and passes both crates' tests.


<div><a href="https://cursor.com/agents/bc-e68b43ab-9c8d-504d-98e7-67dbcafad6cf?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-e68b43ab-9c8d-504d-98e7-67dbcafad6cf&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
