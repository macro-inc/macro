---
pr: 12036
title: "fix(email): filter Mail by attachment type on the server"
date: 2026-11-25
area: "email"
crates:
  - "email"
  - "macro_db_client"
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/filters/email-facets.ts"
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-list-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-list-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/email/AGENTS.md"
  - "crates/macro_db_client/migrations/20261124171740_email_threads_pdf_inbox_view_index.sql"
  - "crates/macro_db_client/migrations/20261124171741_email_threads_image_inbox_view_index.sql"
  - "crates/macro_db_client/migrations/20261124171743_email_threads_document_inbox_view_index.sql"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/soup-live-updates.md"
  - "docs/design/saved-views.md"
severity: user-facing
source: enriched
---

# fix(email): filter Mail by attachment type on the server

[#12036](https://github.com/macro-inc/macro/pull/12036), merged 2026-11-25.

## Symptom

Filtering built-in Mail views by attachment type could show an empty list and Load More even when matching threads existed.

## Root cause

The browser filtered loaded pages whose backend query did not include the attachment restriction.

## Fix

The eligible Mail lists send attachment-kind filters in `email-query.ts` before paging. GraphQL list revalidation refreshes attachment-filtered reads after relevant updates and reconnects.

## How it was found

_not recorded_

## Prevention

`email-view/queries/email-query.test.ts` and `queries/soup/graphql/mail-list-revalidation.test.ts` cover server filter selection and revalidation.

## Prior art

None found.
