---
pr: 10401
title: "fix(email): harden inbound image fetching"
date: 2026-11-12
area: "email"
crates:
  - "email_service"
paths:
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/settings/import_signature/gmail_images/test.rs"
  - "services/email_service/src/util/process_pre_insert/sfs_map.rs"
  - "services/email_service/src/util/process_pre_insert/sfs_map/public_http.rs"
  - "services/email_service/src/util/process_pre_insert/sfs_map/public_http/test.rs"
severity: user-facing
source: enriched
---

# fix(email): harden inbound image fetching

[#10401](https://github.com/macro-inc/macro/pull/10401), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Email image rehosting used an HTTP client without outbound destination validation.

## Fix

Route image fetches through one shared client in `sfs_map/public_http.rs`. Validate that destinations are public for both initial requests and redirects, and disable system proxies.

## How it was found

_not recorded_

## Prevention

The public HTTP client and signature image tests cover address checks and rehosting only from public destinations.

## Prior art

None found.
