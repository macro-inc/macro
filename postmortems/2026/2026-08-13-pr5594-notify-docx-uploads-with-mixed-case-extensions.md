---
pr: 5594
title: "fix(convert): notify DOCX uploads with mixed-case extensions"
date: 2026-08-13
area: "convert"
crates:
  - "convert_service"
paths:
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/mod.rs"
  - "services/convert_service/src/process/test.rs"
severity: user-facing
source: backfilled
---

# fix(convert): notify DOCX uploads with mixed-case extensions

[#5594](https://github.com/macro-inc/macro/pull/5594), merged 2026-08-13.

## Symptom

`process_message` only recognized keys ending in lowercase `.docx` when deciding whether to send the completion or failure callback. The conversion parser accepts extensions case-insensitively, so `.DOCX` uploads could convert successfully while the client received no status update.

## Root cause

_not recorded_

## Fix

Use the same case-insensitive extension behavior for callback routing and add focused tests for mixed-case and trailing-extension cases.

## How it was found

_not recorded_

## Prevention

- `cargo test -p convert_service docx_detection --offline`
- `cargo fmt --all -- --check`

No existing open issue or pull request covers this callback mismatch.

## Prior art

_not recorded_
