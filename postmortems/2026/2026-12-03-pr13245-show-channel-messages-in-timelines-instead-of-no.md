---
pr: 13245
title: "fix(dynamic-ui): show channel messages in timelines instead of No Access"
date: 2026-12-03
area: "dynamic-ui"
crates:
  - "dynamic_ui"
  - "lexical-core"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/Gallery.tsx"
  - "apps/web/src/features/dynamic-ui/core/preview-entity.test.ts"
  - "apps/web/src/features/dynamic-ui/core/preview-entity.ts"
  - "apps/web/src/features/dynamic-ui/generated/types.ts"
  - "apps/web/src/features/dynamic-ui/widgets/Timeline.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/dynamic_ui/AGENTS.md"
  - "crates/dynamic_ui/src/decode.rs"
  - "crates/dynamic_ui/src/snapshots/dynamic_ui__test__the_present_view_schema_is_pinned.snap"
  - "crates/dynamic_ui/src/test.rs"
  - "crates/dynamic_ui/src/view.rs"
  - "packages/lexical-core/generated/dynamic-ui.ts"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: enriched
---

# fix(dynamic-ui): show channel messages in timelines instead of No Access

[#13245](https://github.com/macro-inc/macro/pull/13245), merged 2026-12-03.

## Symptom

Agent-presented timeline entries linked to channel messages showed “No Access” even for channel members.

## Root cause

A timeline reference carried the message ID without a channel ID. The generic item preview could not fetch a channel message from that reference.

## Fix

Require a channel ID for channel message and thread timeline references in `crates/dynamic_ui`. Resolve those references through the channel preview and navigate to the message, omitting unresolved chips.

## How it was found

A reported timeline screenshot showed the unavailable chips for channels the viewer could access.

## Prevention

Add reference decode and validation cases in `crates/dynamic_ui/src/test.rs` and preview resolution cases in `features/dynamic-ui/core/preview-entity.test.ts`.

## Prior art

None found.
