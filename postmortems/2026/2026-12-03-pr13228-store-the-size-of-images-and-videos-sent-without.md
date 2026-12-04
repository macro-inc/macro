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
source: backfilled
---

# fix(channels): store the size of images and videos sent without one

[#13228](https://github.com/macro-inc/macro/pull/13228), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Image and video attachments sent without a size were stored in
`comms_attachments` with null `width` and `height`. Clients then can't
reserve their space, and the channel timeline jumps (about 238 px for a
row of four images) when they load.

Every client path that can omit a size reaches the same write:

| Path | Why the size is missing |
| --- | --- |
| SDK with a user API key: `me.uploadProfilePicture`, then `postToChannel` | The only static image upload an API key can use returns a `StaticImage` with no size, so the post sends `width/height: null` |
| `SendChannelMessage` after `CreateChannelMediaUpload`, `images.byId`, raw REST | Width and height are optional in the request |
| Web paste, drop, or picker | `resolveMediaDimensions` is best effort; a file the browser can't decode (HEIC in Chromium) sends no size |

Making every client measure can't be enforced, so the server measures.

## Fix

```
post / edit ─► MessageService ─► validate_references
                     │
                     ▼
             fill_media_sizes      only static/image and static/video
                     │             attachments that have no size
                     ▼
     StaticMediaSizes port (Arc<dyn>, at most 10 at once)
                     │
                     ▼
     StaticFileMediaSizes ─► GET {static files}/file/{id}   Range: bytes=…
       image: first 256 KiB → media_shape::image_size
              (EXIF orientation; HEIC/AVIF from the meta box)
       video: MP4/MOV: walk top-level boxes 64 KiB at a time → read only
              `moov` → media_shape::mp4::moov_movie (rotation applied)
              WebM/MKV: first bytes → media_shape::matroska
                     │
                     ▼
             repo.create / repo.edit   (comms_attachments.width/height)
```

A measurement that fails, times out (5 s), or finds no size in the headers
leaves the size null and logs a warning with the file id and kind. The
message is still sent. Sizes the sender gave are kept as they are, and a
file already on the message keeps its stored size on edit without a read:
the repository matches attachments by file and size, so a new size would
replace the row and announce a remove and an add.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
