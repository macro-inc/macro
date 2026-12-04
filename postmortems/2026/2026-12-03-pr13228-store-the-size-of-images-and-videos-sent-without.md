---
pr: 13228
title: "fix(channels): store the size of images and videos sent without one"
date: 2026-12-03
area: "channels"
crates:
  - "agent_harness_service"
  - "ai_tools"
  - "authentication_service"
  - "document_storage_service"
  - "external_chat"
  - "media_shape"
  - "messages"
  - "src"
  - "static_file_service_client"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/external_chat/Cargo.toml"
  - "crates/external_chat/src/domain/shape.rs"
  - "crates/external_chat/src/domain/shape/test.rs"
  - "crates/media_shape/AGENTS.md"
  - "crates/media_shape/CLAUDE.md"
  - "crates/media_shape/Cargo.toml"
  - "crates/media_shape/src/heif.rs"
  - "crates/media_shape/src/heif/test.rs"
  - "crates/media_shape/src/image_size.rs"
  - "crates/media_shape/src/image_size/test.rs"
  - "crates/media_shape/src/lib.rs"
  - "crates/media_shape/src/matroska.rs"
  - "crates/media_shape/src/matroska/test.rs"
  - "crates/media_shape/src/mp4.rs"
  - "crates/media_shape/src/mp4/test.rs"
  - "crates/media_shape/src/opus.rs"
  - "crates/messages/AGENTS.md"
  - "crates/messages/Cargo.toml"
  - "crates/messages/src/domain/ports.rs"
  - "crates/messages/src/domain/service.rs"
  - "crates/messages/src/domain/service/test.rs"
  - "crates/messages/src/domain/service/test/media_sizes.rs"
  - "crates/messages/src/lib.rs"
  - "crates/messages/src/outbound/mod.rs"
  - "crates/messages/src/outbound/static_media_sizes.rs"
  - "crates/messages/src/outbound/static_media_sizes/test.rs"
  - "crates/static_file_service_client/AGENTS.md"
  - "crates/static_file_service_client/Cargo.toml"
  - "crates/static_file_service_client/src/lib.rs"
  - "crates/static_file_service_client/src/read_range.rs"
  - "crates/static_file_service_client/src/read_range/test.rs"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/agent_harness_service/src/lib.rs"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/server.rs"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(channels): store the size of images and videos sent without one

[#13228](https://github.com/macro-inc/macro/pull/13228), merged 2026-12-03.

## Symptom

A channel timeline could jump as image or video attachments loaded when their size was omitted at send time.

## Root cause

Message writes accepted absent dimensions and stored null width and height, preventing the client from reserving space.

## Fix

`MessageService` calls `fill_media_sizes` for static media missing a size. The `StaticFileMediaSizes` adapter reads bounded ranges and uses `media_shape` to determine dimensions before persistence.

## How it was found

_not recorded_

## Prevention

`crates/messages/src/domain/service/test/media_sizes.rs`, `src/outbound/static_media_sizes/test.rs`, and the `crates/media_shape/src/` format tests cover backfilling dimensions and parsing.

## Prior art

None found.
