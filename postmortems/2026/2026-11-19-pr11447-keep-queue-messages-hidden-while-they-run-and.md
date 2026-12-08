---
pr: 11447
title: "fix(search): keep queue messages hidden while they run and hand them back on a stop"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/main.rs"
  - "services/search_processing_service/src/process.rs"
  - "services/search_processing_service/src/process/worker.rs"
  - "services/search_processing_service/src/process/worker/test.rs"
severity: user-facing
source: enriched
---

# fix(search): keep queue messages hidden while they run and hand them back on a stop

[#11447](https://github.com/macro-inc/macro/pull/11447), merged 2026-11-19.

## Symptom

Search queue work could run twice after visibility expired. Shutdown could leave received work hidden until the timeout elapsed.

## Root cause

Workers did not renew visibility during processing and had no coordinated stop and hand-back path.

## Fix

Add a bounded visibility heartbeat in `process/worker.rs` and track workers through shutdown. Stop extending visibility when shutdown begins and hand back unfinished work.

## How it was found

_not recorded_

## Prevention

`services/search_processing_service/src/process/worker/test.rs` covers worker supervision and visibility handling.

## Prior art

- [#11389](https://github.com/macro-inc/macro/pull/11389): It added the related replay path for failed or interrupted indexing work.
