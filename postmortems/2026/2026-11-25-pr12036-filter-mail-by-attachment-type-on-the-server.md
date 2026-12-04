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
source: backfilled
---

# fix(email): filter Mail by attachment type on the server

[#12036](https://github.com/macro-inc/macro/pull/12036), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Filtering Mail by attachment type in the built-in views (Inbox, All mail and the tabs built on them) often showed an empty list with only Load More. The browser hid the rows that did not match from pages the server had not filtered, and mail with an attachment of one kind is rare enough that a page of 100 usually holds none. Saved views already asked the server to filter.

## Fix

**Approach.** The built-in Mail lists send the same attachment clause saved views send, so a page comes back full of matching threads. The server's rule (per-thread PDF, image and document flags, by MIME prefix on any message of the thread) and the browser's check apply the same prefixes, so a row is never shown by one and hidden by the other; inline images count as images and plain text and CSV as documents on both sides.

**Where it applies.** Only the lists ordered by the All mail or Inbox timestamp: Signal, Noise, All mail, Archived, Calendar, Favorites, Shared, and saved views. Sent, Drafts, Spam and Trash keep refining the rows they loaded, because the flags are not indexed in their page order and the planner would check every flagged thread of the mailbox.

**Inbox indexes.** Inbox pages sort by their own timestamp, so the existing flag indexes (in All mail order) can't stop at the page limit. Three partial indexes, one per kind and in Inbox order, let an Inbox page read only the threads it returns. They are built concurrently, one per migration, as the earlier flag indexes were.

**Live updates.** The local Mail projection has no attachment facts, so lists with an attachment filter are server-membership lists, as saved views with one already were. The client therefore refetches mounted lists with an attachment filter when an update carries a thread with attachments, following how lists that can contain calls already refetch on updates.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/email-query.test.ts`
- `apps/web/src/lib/queries/soup/graphql/mail-list-revalidation.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`

## Prior art

_not recorded_
