---
pr: 3831
title: "fix: classify connected secondary inboxes as inbox-only"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/links/list.rs"
severity: user-facing
source: enriched
---

# fix: classify connected secondary inboxes as inbox-only

[#3831](https://github.com/macro-inc/macro/pull/3831), merged 2026-06-08.

## Symptom

A secondary mailbox linked to a user could be treated like a standalone user, and a standalone mailbox still needed to support direct messages and assignments.

## Root cause

The `is_inbox_only` check in `list_links_handler` compared the link's account identifiers against those of the requesting user.

## Fix

Compare each link's mailbox address against the email encoded in its own user ID, ignoring case. A mismatch identifies a connected secondary mailbox.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3819](https://github.com/macro-inc/macro/pull/3819): Previous change to classification of inbox-only links, cited in the PR body.
