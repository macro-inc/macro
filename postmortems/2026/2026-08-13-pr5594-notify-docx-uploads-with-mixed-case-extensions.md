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
source: enriched
---

# fix(convert): notify DOCX uploads with mixed-case extensions

[#5594](https://github.com/macro-inc/macro/pull/5594), merged 2026-08-13.

## Symptom

An uploaded `.DOCX` or mixed-case DOCX could convert without a completion or failure callback reaching the client.

## Root cause

`process_message` in `convert.rs` decided whether to notify using a case-sensitive `.docx` suffix check, while conversion accepted mixed case.

## Fix

`convert.rs` uses `is_docx_key` in both callback branches. The helper lowercases ASCII before checking the final `.docx` extension.

## How it was found

_not recorded_

## Prevention

`services/convert_service/src/process/test.rs` covers uppercase and mixed-case extensions, rejects `.docx.tmp`, and rejects a filename without the extension.

## Prior art

None found.
