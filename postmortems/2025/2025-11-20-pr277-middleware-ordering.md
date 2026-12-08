---
pr: 277
title: "fix(email): middleware ordering"
date: 2025-11-20
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/threads/previews/mod.rs"
severity: user-facing
source: enriched
---

# fix(email): middleware ordering

[#277](https://github.com/macro-inc/macro/pull/277), merged 2025-11-20.

## Symptom

_not recorded_

## Root cause

The preview router in `rust/cloud-storage/email_service/src/api/email/threads/previews/mod.rs` registered `link_to_link_uuid_extension` ahead of `attach_link_context` in its `ServiceBuilder`.

## Fix

Move `attach_link_context` to the first layer in the preview router. The UUID extension middleware now runs after link context has been attached.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
