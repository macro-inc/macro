---
pr: 13160
title: "fix(search): leave out Outlook threads trashed before the provider confirms"
date: 2026-12-02
area: "search"
crates:
  - "email"
  - "email_db_client"
  - "search_service"
paths:
  - ".sqlx/query-875e3aac69ee13fbe0724c31ea730d0a19ef44d0e6017255c175f797ea8941bf.json"
  - ".sqlx/query-ee347fd5218325f5837fef3721e0ed9a8498db13e2bee2766562d28e23617ff9.json"
  - "crates/email/src/outbound/email_pg_repo/test/folders.rs"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/search_service/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(search): leave out Outlook threads trashed before the provider confirms

[#13160](https://github.com/macro-inc/macro/pull/13160), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Deleting an email thread from Macro should take it out of search results right away. A Gmail thread already does: the delete writes the TRASH label in the request, and search enrichment drops a thread whose latest message carries TRASH, whatever the index still holds.

An Outlook delete only records a pending trash in the request (`email_pending_mailbox_state`, plus a row in `email_projection_outbox`). Nothing publishes the trash until the projection worker drains that outbox, and only then does the indexer drop the thread. Enrichment never looked at Outlook state, so the thread stayed in results for as long as the outbox took: seconds normally, minutes when a claim waits out its 3 minute lease or a failure backs off.

## Fix

Enrichment now reads the latest message's trash state the way the Important view (`preview_views/important.rs`) and the indexer's `email_message_mailbox_facts` do:

```
in_trash = COALESCE(
    pending in_trash for the message     -- Outlook trash accepted, not yet confirmed
    mailbox_state.in_trash               -- Outlook folder the provider reported
    TRASH label on the message           -- Gmail, as before
)
```

A pending restore (`false`) also wins over a confirmed trash, so a thread restored in Macro comes back to results at once.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
