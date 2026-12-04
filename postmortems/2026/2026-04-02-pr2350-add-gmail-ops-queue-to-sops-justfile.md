---
pr: 2350
title: "fix(email): Add gmail ops queue to sops/justfile"
date: 2026-04-02
area: "email"
crates: []
paths:
  - ".env-local.enc"
  - ".env-localdev.enc"
  - "rust/cloud-storage/email_service/justfile"
severity: user-facing
source: enriched
---

# fix(email): Add gmail ops queue to sops/justfile

[#2350](https://github.com/macro-inc/macro/pull/2350), merged 2026-04-02.

## Symptom

Local email-service setup lacked the operations and retry queues.

## Root cause

The local environment files and the queue setup targets in `email_service/justfile` omitted both queue entries.

## Fix

Add `GMAIL_OPS_QUEUE` and `GMAIL_OPS_RETRY_QUEUE` to both encrypted local environments. Add the matching queues to the local create and purge recipes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
