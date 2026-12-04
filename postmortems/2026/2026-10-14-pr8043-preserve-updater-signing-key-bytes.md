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
source: backfilled
---

# fix(desktop): preserve updater signing key bytes

[#8043](https://github.com/macro-inc/macro/pull/8043), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Write the desktop updater signing key without a trailing newline and verify its bytes in the release script test.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/desktop-signing.test.ts`

## Prior art

_not recorded_
