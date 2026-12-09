---
pr: 8318
title: "fix(nix): fetch the ffmpeg tarball from pinned mirrors"
date: 2026-10-20
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(nix): fetch the ffmpeg tarball from pinned mirrors

[#8318](https://github.com/macro-inc/macro/pull/8318), merged 2026-10-20.

## Symptom

Call recording preview builds failed while fetching the pinned ffmpeg tarball.

## Root cause

The `fetchurl` in `nix/cloud-storage.nix` had one upstream source, and preview builds had no cached artifact to substitute.

## Fix

List two commit-pinned mirrors before the original upstream URL. Keep the fixed content hash so any selected archive must match the expected bytes.

## How it was found

A call recording preview build failed during the upstream outage.

## Prevention

No new regression test added.

## Prior art

None found.
