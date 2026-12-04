---
pr: 4309
title: "fix(email): drop unused Gmail token fetch from UpdateThreadLabels tool"
date: 2026-06-24
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/src/inbound/toolset/update_thread_labels.rs"
severity: user-facing
source: backfilled
---

# fix(email): drop unused Gmail token fetch from UpdateThreadLabels tool

[#4309](https://github.com/macro-inc/macro/pull/4309), merged 2026-06-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`UpdateThreadLabels` fetched a Gmail access token via the tool context's token provider before applying labels, but the AI tool context wires a no-op provider, so it always failed with "Gmail token provider not configured" — on every inbox, primary or delegated. The token is unused: label changes are persisted to the DB and the actual Gmail API calls are enqueued to the `gmail_ops` worker, which fetches its own token. The tool now skips the fetch and works on any inbox. The HTTP route is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
