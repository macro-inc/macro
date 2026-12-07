---
pr: 0
title: "fix(canvas): open legacy canvases whose groups were painted apart"
date: 2026-12-07
area: "canvas"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-canvas/README.md"
  - "apps/web/src/features/block-canvas/core/migrate-legacy.test.ts"
  - "apps/web/src/features/block-canvas/core/migrate-legacy.ts"
severity: user-facing
source: written
---

# fix(canvas): open legacy canvases whose groups were painted apart

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

Some canvases saved by the old editor would not open in the current one and
showed "Interleaved group layers cannot be migrated yet", with no way to reach
their contents.

## Root cause

Legacy groups were membership only: the old editor painted one flat list,
ordering a connected connector by its targets' own sort orders and ignoring its
group, so other items could paint between a group's members. Graphics groups
are one contiguous layer, and `legacyLayout` in `core/migrate-legacy.ts` threw
whenever a group's members were not adjacent in the legacy paint order. Groups
that shared a sort order interleaved the same way.

## Fix

The migration places each group at its topmost member's position in the legacy
paint order, keeps its members' legacy order inside it, and records a migration
note. Items that painted between a group's members now paint below the group.

## How it was found

A user report of a canvas that would not open, traced to the migration error.

## Prevention

`core/migrate-legacy.test.ts` migrates a grouped connector painted apart from
its group and two groups sharing a sort order, both of which threw before.

## Prior art

None found. The check dates from the canvas migration in
[#7609](https://github.com/macro-inc/macro/pull/7609).
