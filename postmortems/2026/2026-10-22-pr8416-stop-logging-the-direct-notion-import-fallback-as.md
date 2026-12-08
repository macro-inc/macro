---
pr: 8416
title: "fix(import): stop logging the direct Notion import fallback as an error"
date: 2026-10-22
area: "import"
crates:
  - "import"
paths:
  - "crates/import/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(import): stop logging the direct Notion import fallback as an error

[#8416](https://github.com/macro-inc/macro/pull/8416), merged 2026-10-22.

## Symptom

Expected misses in direct Notion page import produced error logs even when fallback import handled the page.

## Root cause

The direct path in `crates/import/src/domain/service.rs` used plain `instrument(err)`, which logged its returned miss at error level before fallback.

## Fix

Set `err(level = "debug")` on `import_notion_page_direct`. The fallback and final outcome retain their own logs.

## How it was found

Production logs showed 859 missing-fetch-tool errors and 51 final page import failures.

## Prevention

No new regression test added.

## Prior art

None found.
