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
source: backfilled
---

# fix(email): harden inbound image fetching

[#10401](https://github.com/macro-inc/macro/pull/10401), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Email image rehosting fetches the images that signatures (saved or imported from Gmail) and contact photos reference. It used a client that connected to any address the image host resolved to, followed redirects without checking them, honoured system proxy settings, and was rebuilt for every image.

## Fix

- One shared client (`sfs_map/public_http.rs`) used by every public image fetch:
  - its DNS resolver refuses a name when any address it resolves to is non-public (private, loopback, link-local and metadata, CGNAT, `0/8`, unique-local, multicast, reserved; IPv6 that wraps IPv4 is judged as that IPv4). The check runs on the lookup reqwest connects with.
  - IP-literal hosts, which skip the resolver, are checked before the request and on every redirect hop; redirects stop after five.
  - system proxies are ignored.
- Timeouts and the 10 MB streaming cap are unchanged. A refused fetch fails like any other failed fetch, leaving the image as it was.
- Fetch and upload errors name only the host, not the full URL.
- The guard is a local copy on purpose; it moves to a shared fetch crate in a follow-up.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
