---
pr: 6625
title: "fix(lexical-service): announce agent sessions with a reply-target parent"
date: 2026-09-20
area: "lexical-service"
crates:
  - "lexical-service"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "services/lexical-service/src/endpoints/extract-reply.test.ts"
  - "services/lexical-service/src/endpoints/extract-reply.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs"
severity: user-facing
source: enriched
---

# fix(lexical-service): announce agent sessions with a reply-target parent

[#6625](https://github.com/macro-inc/macro/pull/6625), merged 2026-09-20.

## Symptom

Agent-session announcements in channels displayed “Unknown Reply Target.”

## Root cause

`agent-announcement.ts` still passed the old channel ID field into a reply node that required a parent object. The serialized empty parent was rejected by the reader.

## Fix

Build a typed parent for channel and document announcements, with support for the legacy input. Update the extraction response in `services/lexical-service/src/endpoints/extract-reply.ts` to emit the same parent shape.

## How it was found

A report identified the broken announcement, and replaying the announcement payload reproduced the empty parent. The service type check also showed a field mismatch.

## Prevention

Add reply-target endpoint tests in `services/lexical-service/src/endpoints/` and run endpoint tests in `.github/workflows/web-app-check-main.yml`.

## Prior art

- [#6443](https://github.com/macro-inc/macro/pull/6443): changed the reply target from a channel ID to a typed parent.
