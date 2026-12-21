---
pr: 20261221
title: "fix(static-files): scope internal authentication to service requests"
date: 2026-12-21
area: "static-files"
crates:
  - "static_file_service_client"
paths:
  - "crates/clients/services/static_file_service_client/src/lib.rs"
  - "crates/clients/services/static_file_service_client/src/put_file.rs"
  - "crates/clients/services/static_file_service_client/src/put_file/test.rs"
severity: user-facing
source: written
---

# fix(static-files): scope internal authentication to service requests

Local change pending a pull request. The numeric identifier is the date until a pull request is assigned.

## Symptom

Remote file downloads and presigned storage uploads included an internal service credential.

## Root cause

The static file client used one HTTP client for reservations and byte transfers. Its default authentication header followed requests to other origins.

## Fix

Use a second client for the source GET and upload PUT. Both clients use the same timeout settings. Only the service client sets the authentication header.

## How it was found

Code review traced the default header through the upload helper. A request capture with synthetic credentials confirmed it reached storage.

## Prevention

A regression test checks all three requests, including the presence of the credential on the reservation and its absence on both transfers.

## Prior art

[#11583](https://github.com/macro-inc/macro/pull/11583) removed signed URLs from upload errors. Preserve that protection on both external requests.
