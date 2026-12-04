---
pr: 8318
title: "fix(nix): fetch the ffmpeg tarball from pinned mirrors"
date: 2026-10-20
area: "nix"
crates: []
paths:
  - "nix/cloud-storage.nix"
severity: user-facing
source: backfilled
---

# fix(nix): fetch the ffmpeg tarball from pinned mirrors

[#8318](https://github.com/macro-inc/macro/pull/8318), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

The call-recording preview Lambda's ffmpeg layer is built from `ffmpeg-7.0.2-amd64-static.tar.xz`, and `johnvansickle.com` is its only source. That host has been unreachable since at least 11:30 UTC today. PR previews have no S3 Nix cache, so they fetch the tarball and fail: for example, the `call-recording` preview on #8274. Deploys aren't affected, because they substitute the built Lambda from the cache.

The Wayback Machine, `tarballs.nixos.org`, and Internet Archive items have no copy.

## Fix

- `nix/cloud-storage.nix`: `fetchurl` now takes `urls` and tries them in this order:
  1. `raw.githubusercontent.com/1871847400/mikufans@95396855…/docker/backend/ffmpeg-7.0.2-amd64-static.tar.xz`
  2. `raw.githubusercontent.com/DAIRO-HY/DairoMusicSearch@e49a8c67…/document/docker/ffmpeg-7.0.2-amd64-static.tar.xz`
  3. The upstream `johnvansickle.com` URL.
- Both copies are pinned to commit SHAs and are byte-identical to upstream: SHA-256 `abda8d77…cf67`, 41,888,096 bytes. That digest is the same one macro's `package-ffmpeg.sh` and many other projects pin. The fixed-output hash is unchanged, so Nix rejects anything else.
- Mirrors come first so a dead upstream doesn't add retry delay to every uncached build. If both mirrors disappear, the upstream URL still works.
- Output paths are unchanged:
  - The archive is `gjvvlfdc…`.
  - The layer is `qp0z4aylpbxhp3zj2zbnkb72s3bqqp61`.
  - The `deploy-lambda-call_recording_preview_handler` output matches `main`.

  Cached builds still apply, and nothing redeploys.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
