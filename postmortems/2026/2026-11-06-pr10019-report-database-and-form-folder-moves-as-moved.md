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
source: enriched
---

# fix(entity): report database and form folder moves as moved, and accept drops on Drive's root

[#10019](https://github.com/macro-inc/macro/pull/10019), merged 2026-11-06.

## Symptom

Moving a database or form into a folder succeeded but displayed a failure toast.

## Root cause

After the write, the mutation effects resolver attempted to build Soup patches for entity kinds that have no Soup record.

## Fix

The resolver skips Soup patches for databases and forms. The client recognizes typed success despite an effects-only error and can use the existing refetch to reconcile.

## How it was found

_not recorded_

## Prevention

`graphql_entity_mutation/src/mutations/test.rs`, `graphql-entity-mutations.test.ts`, and `folder-drop-zone.test.tsx` cover server effects, result handling, and root drops.

## Prior art

None found.
