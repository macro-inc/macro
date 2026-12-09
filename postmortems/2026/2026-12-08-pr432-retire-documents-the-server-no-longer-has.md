---
pr: 432
title: "fix(soup): retire cached documents the server no longer has"
date: 2026-12-08
area: "soup"
crates:
  - "graphql_soup"
  - "complete_graph"
  - "web"
paths:
  - "apps/web/src/lib/core/component/FileList/itemOperations.test.ts"
  - "apps/web/src/lib/core/component/FileList/itemOperations.ts"
  - "apps/web/src/lib/queries/storage/entity-mutations.ts"
  - "crates/graphql/complete_graph/AGENTS.md"
  - "crates/graphql/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/graphql/graphql_soup/AGENTS.md"
  - "crates/graphql/graphql_soup/src/objects.rs"
  - "crates/graphql/graphql_soup/src/resolvers.rs"
  - "postmortems/2026/2026-12-08-pr432-retire-documents-the-server-no-longer-has.md"
severity: user-facing
source: written
---

# fix(soup): retire cached documents the server no longer has

[#432](https://github.com/macro-inc/macro-internal/pull/432).

## Symptom

A user on the desktop app could not remove the seeded onboarding tasks and
guide. Deleting one reported success, and deleting through the AI assistant failed, but the
documents stayed in every list.

## Root cause

The documents had been permanently deleted on the server, but the desktop
cache still held them. Two gaps kept them there:

- `soupUpdates` dropped an `Updated` patch whose by-id read found no visible
  row, and a purge publishes no Soup patch of its own. Only
  calls turned that miss into a tombstone, so nothing ever retired the copy.
- `deleteItem` read the document's access first. The read answered 404, the
  level came back `undefined`, and the code took the non-owner branch: a
  history removal, which succeeded and reported the delete as done.

## Fix

`soupUpdates` now answers a missing document with a `GraphqlCacheDeletion`, as
it already did for calls. On the web, a delete of a document the caller can no
longer open (404, 410, 401 or 403 on the access read) drops the cached record
(`forgetMissingEntity`, fenced against reads in flight) and reads again the
lists the cache does not maintain; a refused one also leaves history. Any other
failed read fails the delete instead of reporting success. `trashEntity`, which
Drive and project files call directly, does the same when the server refuses
the trash of a document it no longer has.

## How it was found

A user report. Production traces showed the document reads answering 404, the
hydration-miss warnings at the moment the rows disappeared, and the delete
going to the history endpoint.

## Prevention

`soup_patches` tests assert that a missing document update emits a tombstone
while other kinds still omit it. `itemOperations` tests cover a missing
document with and without a live cache, a refused one, a failed access read,
and a trash the server refuses for a missing and for an existing document.

## Prior art

- [#12526](https://github.com/macro-inc/macro/pull/12526): a client closed or
  offline at deletion time never gets the deletion; left as a follow-up there.
- [postmortems/2026/2026-11-20-pr11688-leave-items-in-the-trash-out-of-search-results.md](2026-11-20-pr11688-leave-items-in-the-trash-out-of-search-results.md):
  the server, not the client, must decide what is deleted.
- [#13573](https://github.com/macro-inc/macro/pull/13573): a stale read
  overwrote an optimistic delete; same family of deletion not re-asserted.
