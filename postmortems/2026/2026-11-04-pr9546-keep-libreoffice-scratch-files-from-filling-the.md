---
pr: 9546
title: "fix(convert): keep LibreOffice scratch files from filling the task disk"
date: 2026-11-04
area: "convert"
crates:
  - "convert_service"
paths:
  - "infra/stacks/convert-service/index.ts"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/src/api/convert.rs"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/mod.rs"
  - "services/convert_service/src/process/test.rs"
severity: user-facing
source: enriched
---

# fix(convert): keep LibreOffice scratch files from filling the task disk

[#9546](https://github.com/macro-inc/macro/pull/9546), merged 2026-11-04.

## Symptom

Document conversions failed and then timed out as the service ran out of ephemeral disk space.

## Root cause

LibreOffice scratch files from killed or crashed children were outside the per-job directory and survived normal job cleanup.

## Fix

The conversion child uses a `TMPDIR` inside its job folder so cleanup removes its scratch data. The convert-service queue also raises its visibility timeout to 300 seconds to avoid redelivery during a running conversion.

## How it was found

Logs showed repeated `No space left on device` errors alongside conversion failures. Task metrics showed the disk reaching its 20 GiB reservation.

## Prevention

`services/convert_service/src/process/test.rs` adds conversion process coverage.

## Prior art

- [#7885](https://github.com/macro-inc/macro/pull/7885): Earlier fix making job folder cleanup tolerate a missing directory.
