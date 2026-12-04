---
pr: 8887
title: "fix(local): presign local files for this machine's name in static stacks"
date: 2026-10-27
area: "local"
crates: []
paths:
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
severity: internal
source: backfilled
---

# fix(local): presign local files for this machine's name in static stacks

[#8887](https://github.com/macro-inc/macro/pull/8887), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

A static-frontend stack's `LOCAL_AWS_PUBLIC_URL` was `https://localhost:<proxy>/local-storage`, so presigned media URLs (documents, WhatsApp attachments) failed with `ERR_CONNECTION_REFUSED` in a browser on another machine, such as a laptop on the tailnet using the stack's hostname.

## Fix

- `LOCAL_AWS_PUBLIC_URL` (and the local document CloudFront base built from it) uses `frontend::https_origin`: this machine's hostname on the proxy port, which the proxy certificate covers in both flavors. `FRONTEND_ORIGIN` is unchanged.
- `local_env` test covers the hostname origin; `docs/development/running-locally.md` notes it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
