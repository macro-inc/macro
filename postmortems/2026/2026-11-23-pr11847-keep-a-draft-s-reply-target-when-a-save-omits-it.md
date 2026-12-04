---
pr: 11847
title: "fix(email): keep a draft's reply target when a save omits it"
date: 2026-11-23
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-a1e118e0926d66c8c753de34a785f7f92c809f92eccbc9c50336965c78fde5e0.json"
  - ".sqlx/query-f507236484373d80d349919659b8bb9553b4b5d47fe447cf0b9fee591168fca2.json"
  - "crates/email/src/domain/models/draft.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/db_types.rs"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
severity: user-facing
source: enriched
---

# fix(email): keep a draft's reply target when a save omits it

[#11847](https://github.com/macro-inc/macro/pull/11847), merged 2026-11-23.

## Symptom

Updating only a reply draft's content could remove it and its attachments from the thread composer.

## Root cause

The draft upsert treated an omitted `replying_to_id` as null, overwriting the association used by the thread and provider.

## Fix

`service/draft.rs` reuses the stored reply target when an update omits it. The email repository selects and maps the existing target so the update can preserve it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
