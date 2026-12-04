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
source: backfilled
---

# fix(dynamic-ui): show channel messages in timelines instead of No Access

[#13245](https://github.com/macro-inc/macro/pull/13245), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A timeline an agent presented showed "No Access" under every event that pointed at a channel message.

## Fix

A view's entity ref can now carry `channelId`, and presenting a view refuses a `channel_message` or `channel_thread` ref without it. The timeline shows such a ref as its channel and opens it at the message, and leaves out any entity it cannot load instead of showing No Access.

## How it was found

_not recorded_

## Prevention

- `dynamic_ui` tests: a channel message with its channel decodes and round-trips; a timeline ref without it is refused with its place (list refs are not checked: a list shows a message ref as unavailable either way); the problem never repeats view content; schema snapshot updated, with doc comments saying a `channel` ref takes a channel id.
- `previewEntity` tests (pure): a channel message renders as its channel preview with the message id; unloadable refs (no channel, `user`) render no chip. The click path (channel at the message) is checked in the browser below.
- Regenerated specta types and tool types; `bun run type-check`, `just check`, `cargo test -p agent_fold` pass.
- Screenshots from the web app against hosted dev, using a new gallery timeline (`/app/component/dynamic-ui`, "timeline · channel messages") with one channel-message ref that carries its channel and one that does not. Names and photos in the channel shot are masked.

Before (main): both refs show "No Access".



After: the ref with its channel shows the channel's chip; the ref without it shows no chip.



After clicking the chip: the channel opens in a split, scrolled to that message and highlighting it.

## Prior art

_not recorded_
