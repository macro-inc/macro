---
pr: 4174
title: "fix(ai): include images when reading markdown via Read tool"
date: 2026-06-18
area: "ai"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/documents/src/inbound/toolset/read_content.rs"
severity: user-facing
source: enriched
---

# fix(ai): include images when reading markdown via Read tool

[#4174](https://github.com/macro-inc/macro/pull/4174), merged 2026-06-18.

## Symptom

Images embedded in Markdown were missing from the AI read tool's response.

## Root cause

`MarkdownNode` represented text nodes without variants for embedded images.

## Fix

`read_content.rs` makes `MarkdownNode` a tagged enum and converts `NewMdNode` variants into generic nodes, image URLs, or stored-image IDs. The tool response can now describe images alongside text.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2796](https://github.com/macro-inc/macro/pull/2796): Added missing document comments to the same read-content tool.
