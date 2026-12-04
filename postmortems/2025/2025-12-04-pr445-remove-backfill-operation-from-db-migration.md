---
pr: 445
title: "fix(macrodb): Remove backfill operation from db migration"
date: 2025-12-04
area: "macrodb"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/migrations/20251202193438_email_message_names.sql"
severity: user-facing
source: backfilled
---

# fix(macrodb): Remove backfill operation from db migration

[#445](https://github.com/macro-inc/macro/pull/445), merged 2025-12-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Updating the db migration for the changes I just merged to not perform the backfill as a sql update operation.

While this works fine in dev and locally, the scale of prod results in a bunch of locks while the large amount of messages are updating.

We don't even _need_ to backfill this stuff, as all the logic for fetching contact names is a coalesce on the email_contacts table anyway. The backfill was just putting what was already in email_contacts into the email_message / email_recipients table.

I ran the old migration in dev already so i'll manually revert the changes it made, update the `_sqlx_migrations` table accordingly, and rerun this new migration.

The prod one I cancelled midway through so it effectively didn't run, so no changes are needed there.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
