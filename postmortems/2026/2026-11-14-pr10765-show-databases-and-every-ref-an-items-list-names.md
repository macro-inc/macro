---
pr: 10765
title: "fix(agent-cards): show databases and every ref an items list names"
date: 2026-11-14
area: "agent-cards"
crates:
  - "dynamic_ui"
  - "lexical-core"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/agent-cards/components/cards.test.tsx"
  - "apps/web/src/features/agent-cards/components/reference-card.tsx"
  - "apps/web/src/features/agent-cards/core/labels.ts"
  - "apps/web/src/features/dynamic-ui/generated/types.ts"
  - "apps/web/src/features/dynamic-ui/widgets/List.test.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/dynamic_ui/src/lib.rs"
  - "crates/dynamic_ui/src/snapshots/dynamic_ui__test__the_present_view_schema_is_pinned.snap"
  - "crates/dynamic_ui/src/test.rs"
  - "crates/dynamic_ui/src/view.rs"
  - "packages/lexical-core/generated/dynamic-ui.ts"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: backfilled
---

# fix(agent-cards): show databases and every ref an items list names

[#10765](https://github.com/macro-inc/macro/pull/10765), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

An agent that built a database could only present it with a list widget, because cards had no database kind. The list looks up its refs through soup id filters, and soup has no database filter, so the ref was dropped and the card read "0 items · Nothing matches." This happens with every model.

## Fix

- Cards take a `database` item (`CardItemType::Database`), opening the database.
- An items list shows every ref it names: the soup row when soup returns it, otherwise a row loaded by id with the viewer's own access. A deleted or inaccessible item shows as unavailable, with no title and no link. A kind no card loads shows as a plain unavailable row. An items list with no refs is not drawn.
- The present guidance lists databases among card items and tells agents to give a built table's or view's `webUrl()` in the lead-in, since a database card opens on the first tab.
- Regenerated the view types, agent-fold types and AI tool schemas.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-cards/components/cards.test.tsx`
- `apps/web/src/features/dynamic-ui/widgets/List.test.tsx`

## Prior art

_not recorded_
