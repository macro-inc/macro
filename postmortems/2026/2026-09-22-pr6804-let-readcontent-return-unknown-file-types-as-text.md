---
pr: 6804
title: "fix(documents): let ReadContent return unknown file types as text or a download url"
date: 2026-09-22
area: "documents"
crates:
  - "documents"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/documents/src/inbound/toolset/read_content.rs"
severity: user-facing
source: backfilled
---

# fix(documents): let ReadContent return unknown file types as text or a download url

[#6804](https://github.com/macro-inc/macro/pull/6804), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ReadContent` refused any document without a recognized file type (an extensionless upload like a trace file, or types such as `.toml`, `.ics`, images and archives), so agents over MCP couldn't read or fetch them at all. Those files now fall back to the raw stored file: UTF-8 content up to 512 KiB comes back inline as text, and anything binary or larger comes back as a new `Content::Download { url }` variant holding a presigned download URL. The download stops reading as soon as the cap is exceeded, so large media is never buffered.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
