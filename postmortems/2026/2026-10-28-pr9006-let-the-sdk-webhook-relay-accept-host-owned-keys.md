---
pr: 9006
title: "fix(local): let the SDK webhook relay accept host-owned keys on Linux"
date: 2026-10-28
area: "local"
crates: []
paths:
  - "infra/local/sdk-webhook-relay/Dockerfile"
severity: internal
source: enriched
---

# fix(local): let the SDK webhook relay accept host-owned keys on Linux

[#9006](https://github.com/macro-inc/macro/pull/9006), merged 2026-10-28.

## Symptom

On Linux, local stack startup failed to open the SDK webhook reverse tunnel with a public-key permission error.

## Root cause

The host-owned key file retained its Linux UID through a bind mount, and the relay's SSH server rejected its ownership under strict mode.

## Fix

`infra/local/sdk-webhook-relay/Dockerfile` disables SSH strict ownership checks for the local relay. It can read the host-mounted authorized key.

## How it was found

The relay log reported that it refused authentication because of the mounted key file's ownership or mode.

## Prevention

No new regression test added.

## Prior art

- [#5325](https://github.com/macro-inc/macro/pull/5325): addressed the SDK webhook relay in the local stack.
