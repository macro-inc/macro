---
pr: 10019
title: "fix(entity): report database and form folder moves as moved, and accept drops on Drive's root"
date: 2026-11-06
area: "entity"
crates:
  - "graphql_entity_mutation"
  - "web"
paths:
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/entity/bulk-edit/folder-destinations.ts"
  - "apps/web/src/features/next-soup/actions/folder-drop-zone.test.tsx"
  - "apps/web/src/features/next-soup/actions/folder-drop-zone.tsx"
  - "apps/web/src/lib/service-clients/service-storage/graphql-entity-mutations.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-entity-mutations.ts"
  - "crates/graphql_entity_mutation/src/mutations.rs"
  - "crates/graphql_entity_mutation/src/mutations/test.rs"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(entity): report database and form folder moves as moved, and accept drops on Drive's root

[#10019](https://github.com/macro-inc/macro/pull/10019), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Dragging a database or form onto a folder moved it, but the UI toasted "Failed to move to folder". The move's result resolved `effects` (its Soup cache patches), and databases and forms have no Soup record, so that field errored after the write committed. The client treated any GraphQL error as a failed write. Dragging the item back onto the sidebar's **Drive** row did nothing, because the root row was not a drop target.

## Fix

- **Server** (`graphql_entity_mutation`): the `effects` resolver skips database and form entities, which Drive lists outside Soup. Any other entity type Soup cannot represent is still a GraphQL error.
- **Client** (`graphql-entity-mutations.ts`): a typed `GraphqlMutationSuccess` is no longer failed by an error under `results[n].effects`. The write returns no patches, the error is recorded on the `entity.*` span, and the existing Soup refresh fetches the change. Any other error still fails the write.
- **Drive root drop**: folder drop targets take `null` for Drive's root. The sidebar **Drive** row accepts rows that sit in a folder and moves them out through **Remove from folder**, with its toasts.
- Docs: `docs/agent-guide/files.md` and `navigation.md`.

Decisions:
- Not fixed here: the folder chip that stays on databases and forms after their folder is deleted. It is a different path. Trashing a folder cascades to its documents, chats and subfolders but not to its databases and forms, which keep pointing at the trashed folder. That needs its own decision about the cascade.
- #9851 also edits `graphql-entity-mutations.ts` and adds a test file at the same path, so whichever merges second needs a merge. #9783 touches none of these files.

MACRO-4944

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/folder-drop-zone.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/graphql-entity-mutations.test.ts`

## Prior art

_not recorded_
