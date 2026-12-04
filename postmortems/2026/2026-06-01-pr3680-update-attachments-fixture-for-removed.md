---
pr: 3680
title: "fix(comms): update attachments fixture for removed organization channel type"
date: 2026-06-01
area: "comms"
crates: []
paths:
  - "rust/cloud-storage/comms_db_client/fixtures/attachments.sql"
  - "rust/cloud-storage/comms_db_client/fixtures/mentions.sql"
  - "rust/cloud-storage/comms_db_client/fixtures/mentions_extended.sql"
severity: user-facing
source: enriched
---

# fix(comms): update attachments fixture for removed organization channel type

[#3680](https://github.com/macro-inc/macro/pull/3680), merged 2026-06-01.

## Symptom

_not recorded_

## Root cause

Channel fixtures still seeded the removed organization type with an organization ID.

## Fix

Change the seeded rows to private channels with null organization IDs. Apply the change to the attachments and both mentions fixture sets.

## How it was found

_not recorded_

## Prevention

Update `comms_db_client/fixtures/attachments.sql`, `mentions.sql`, and `mentions_extended.sql` to use a supported channel type.

## Prior art

None found.
