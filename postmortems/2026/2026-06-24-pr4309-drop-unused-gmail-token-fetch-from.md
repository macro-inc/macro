---
pr: 4309
title: "fix(email): drop unused Gmail token fetch from UpdateThreadLabels tool"
date: 2026-06-24
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/src/inbound/toolset/update_thread_labels.rs"
severity: user-facing
source: enriched
---

# fix(email): drop unused Gmail token fetch from UpdateThreadLabels tool

[#4309](https://github.com/macro-inc/macro/pull/4309), merged 2026-06-24.

## Symptom

The AI email label tool failed with “Gmail token provider not configured” for primary and delegated inboxes.

## Root cause

`UpdateThreadLabels` called the no-op token provider in the tool context even though the queued label worker fetches its own token.

## Fix

Remove the token lookup in `update_thread_labels.rs`. Call the label service directly so it can persist the label update and enqueue provider work.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
