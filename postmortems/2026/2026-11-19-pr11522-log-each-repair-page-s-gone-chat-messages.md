---
pr: 11522
title: "fix(search): log each repair page's gone chat messages"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/domain/chat_message_repair.rs"
  - "services/search_processing_service/src/domain/chat_message_repair/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): log each repair page's gone chat messages

[#11522](https://github.com/macro-inc/macro/pull/11522), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The deleted chat message repair (#11488) put each page's sample of gone messages only on its span, and a dev dry run showed traces keep too few of those pages to read it. Each page that finds gone messages now also logs one `info` event with the job id, the mode, the counts and up to 10 gone `chat_id:message_id` ids, so a production dry run's finds can be checked against `ChatMessage` from the logs, which keep this service's `info` events. The README's dev recipe also used a host that no longer resolves; it now uses the typed gateway URLs (`dev-gateway.macro.com/search-processing`, `gateway.macro.com/search-processing`) and the service's own `INTERNAL_API_KEY` through `doppler run`, the path the dev runs used.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
