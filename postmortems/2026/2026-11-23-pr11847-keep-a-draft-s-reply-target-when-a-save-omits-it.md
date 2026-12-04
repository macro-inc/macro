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
source: backfilled
---

# fix(email): keep a draft's reply target when a save omits it

[#11847](https://github.com/macro-inc/macro/pull/11847), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Saving a stored draft without `replying_to_id` wrote the reply target as null. The SDK's `EmailDraft.update()` and other REST clients that edit only a draft's content omit it, and the web thread view finds a reply draft by that target. So after an update the draft dropped out of its thread, the reply composer opened empty, and its attachments were not shown. The provider draft also lost its In-Reply-To.

## Fix

```
before: update(body) ──▶ upsert_draft(replying_to_id = NULL) ──✕ thread view finds no reply draft
after:  update(body) ──▶ keep_stored_reply_target ──▶ authorized_reply_target ──▶ upsert
                         (stored draft's target)       ├─ ok: same check as a sent one
                                                       └─ not found: a draft save in its own inbox drops it
                                                          and saves the content; a send or inbox move is refused
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
