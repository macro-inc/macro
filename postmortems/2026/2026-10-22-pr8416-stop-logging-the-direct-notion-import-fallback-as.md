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
source: backfilled
---

# fix(import): stop logging the direct Notion import fallback as an error

[#8416](https://github.com/macro-inc/macro/pull/8416), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

`import_notion_page_direct` is the no-model fast path for Notion page import. When it can't handle a page, `process_notion_page` logs the reason at INFO ("direct notion import failed; trying the agent") and runs the agent import. The final outcome is logged at WARN only if that also fails. The fast path was also annotated `#[instrument(err)]`, so every expected miss logged a second time at ERROR.

The fast path misses whenever the connector has no `notion-fetch`/`fetch` tool (the connectors in use last week didn't), and for database objects and truncated pages. Prod, 2026-10-13 → 10-20, document-cognition-service: 859 ERROR lines at `crates/import/src/domain/service.rs:591` ("connector exposes no notion-fetch tool"). Only 51 page imports actually failed. ([logs](https://us5.datadoghq.com/logs?query=service%3Adocument-cognition-service%20status%3Aerror%20%40error%3A%22connector%20exposes%20no%20notion-fetch%20tool%22&from_ts=1791934200000&to_ts=1792539000000&live=false))

## Fix

- Record the fast path's error at debug level (`err(level = "debug")`) instead of ERROR, keeping `err` on the `Result` function per CS-22. The INFO fallback log and the WARN on a final failure remain. This changes logging only; there's no test, since nothing else changes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
