---
pr: 8043
title: "fix(desktop): preserve updater signing key bytes"
date: 2026-10-14
area: "desktop"
crates:
  - "web"
paths:
  - ".github/workflows/build_desktop_on_tag.yml"
  - "apps/web/scripts/desktop-signing.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/sign_desktop_updates.sh"
severity: internal
source: enriched
---

# fix(desktop): preserve updater signing key bytes

[#8043](https://github.com/macro-inc/macro/pull/8043), merged 2026-10-14.

## Symptom

The Tauri updater signer rejected the signing key written by the desktop release job.

## Root cause

`sign_desktop_updates.sh` used raw `jq` output with its default trailing newline, altering the key bytes.

## Fix

The signing script and generated workflow use `jq -jer` to emit the key without appending a newline. The signer receives the original bytes.

## How it was found

_not recorded_

## Prevention

`apps/web/scripts/desktop-signing.test.ts` compares the file supplied to the signer byte-for-byte with the fixture.

## Prior art

None found.
