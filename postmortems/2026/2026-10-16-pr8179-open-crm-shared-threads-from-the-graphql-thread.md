---
pr: 8179
title: "fix(email): open CRM-shared threads from the GraphQL thread lookup"
date: 2026-10-16
area: "email"
crates:
  - "complete_graph"
  - "document_storage_service"
  - "email"
  - "graphql_initiative"
  - "graphql_soup"
paths:
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/email_archive.rs"
  - "crates/complete_graph/src/schema/test/initiative.rs"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service.rs"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/previews/test.rs"
  - "crates/email/src/domain/service/thread.rs"
  - "crates/graphql_initiative/src/test/soup.rs"
  - "crates/graphql_soup/AGENTS.md"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/loaders/test.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(email): open CRM-shared threads from the GraphQL thread lookup

[#8179](https://github.com/macro-inc/macro/pull/8179), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Opening a CRM-shared email thread from a company's Emails tab 404s when the
GraphQL soup transport is on (`enable-graphql-soup`). The row is badged
SHARED and the list shows it, but `/app/mail/<thread id>` renders "Whoops!
It doesn't look like a file exists at this link" and the breadcrumb stays a
skeleton. Repro on dev: thread `01a1458b-8341-78a2-9cf1-5e99e1804ea5` lives
in a teammate's inbox; the viewer and the owner are both admins of a
CRM-enabled team, the thread has an external participant, and no
`entity_access` row exists. Access comes purely from the team-CRM grant.

The CRM list reads teammates' threads through Soup's CRM scope, and the REST
route `GET /email/threads/{id}` authorizes through `get_thread_access`, whose
query includes that grant. The GraphQL `emailThread` lookup went through the
Soup item loader instead, whose email leg scoped threads to the viewer's own
inbox links plus `entity_access` shares, so the thread resolved to nothing
and the client mapped it to `NOT_FOUND`.

## Fix

The loader no longer sends email threads through Soup. It mints view
receipts through entity access, the single rule the REST route and the other
GraphQL email edges (`messages`, `cacheProjection`, metadata) already use,
and hydrates the authorized threads through a receipt-gated preview read in
the email domain. Other entities keep hydrating through one filtered Soup
request per user.

```
before   emailThread ─► SoupItemLoader ─► Soup email leg
                        (viewer link ids + entity_access shares) ─► None ─► 404

after    emailThread ─► SoupItemLoader ─► EntityAccessEmailThreadReader
                          ├─ generate_email_thread_view_access_receipts
                          │    (owner, share, project, team-CRM grant)
                          └─ EmailThreadPreviewService
                               ::get_email_thread_previews_by_receipts
                               (preview in the owning inbox's view,
                                exact id filter)                   ─► thread
```

The preview renders in the view of the inbox that owns the thread, the same
way the CRM list renders teammates' threads, so the row and the detail agree.
The receipts settle who may read; the preview query only renders.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
