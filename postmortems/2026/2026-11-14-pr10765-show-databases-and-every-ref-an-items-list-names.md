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
source: enriched
---

# fix(agent-cards): show databases and every ref an items list names

[#10765](https://github.com/macro-inc/macro/pull/10765), merged 2026-11-14.

## Symptom

An agent could build a database but produce an empty items widget when it tried to
present that database.

## Root cause

Reference cards lacked a database type, and the list widget resolved refs only through
Soup ID filters, which have no database filter.

## Fix

`crates/dynamic_ui/src/lib.rs` adds a database card kind.
`apps/web/src/features/agent-cards/components/reference-card.tsx` can load a database
preview, and `apps/web/src/features/dynamic-ui/widgets/List.tsx` looks up missing refs
individually with viewer access and keeps unavailable entries visible.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agent-cards/components/cards.test.tsx` and
`apps/web/src/features/dynamic-ui/widgets/List.test.tsx` cover database and list
references. `crates/dynamic_ui/src/test.rs` updates the pinned schema.

## Prior art

- [#5065](https://github.com/macro-inc/macro/pull/5065): Also fixes referenced entities disappearing from an AI list.
