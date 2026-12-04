---
pr: 9006
title: "fix(local): let the SDK webhook relay accept host-owned keys on Linux"
date: 2026-10-28
area: "local"
crates: []
paths:
  - "infra/local/sdk-webhook-relay/Dockerfile"
severity: internal
source: backfilled
---

# fix(local): let the SDK webhook relay accept host-owned keys on Linux

[#9006](https://github.com/macro-inc/macro/pull/9006), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

On Linux hosts, `just stack up` fails after starting services:

```
Error: SDK webhook SSH reverse tunnel exited with exit status: 255:
sdk-webhook@127.0.0.1: Permission denied (publickey).
```

The relay logs `Authentication refused: bad ownership or modes for file /etc/ssh/authorized_keys/sdk-webhook`. Docker bind mounts on Linux keep the host uid, so the mounted key belongs to the developer rather than root or `sdk-webhook`, and sshd's `StrictModes` rejects it. Docker Desktop on macOS maps the file to root, so Macs don't hit this.

## Fix

- Add `StrictModes no` to the relay's sshd config in `infra/local/sdk-webhook-relay/Dockerfile`. The relay is published on `127.0.0.1` only, so the ownership check adds nothing; disabling it is simpler than copying and chowning keys at container start.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
