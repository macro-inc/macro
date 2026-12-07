---
pr: 9270
title: "fix(email-compose): stop the Attach tooltip from dropping picked files"
date: 2026-10-31
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/directive/fileSelector.ts"
severity: user-facing
source: enriched
---

# fix(email-compose): stop the Attach tooltip from dropping picked files

[#9270](https://github.com/macro-inc/macro/pull/9270), merged 2026-10-31.

## Symptom

Picking a file from the email composer or reply paperclip could return without an attachment chip or error.

## Root cause

The tooltip trigger reran its ref and removed the hidden file input while the native picker was still open.

## Fix

Change `fileSelector.ts` to create the file input per picker interaction. The open picker's input can survive the trigger cleanup long enough to deliver its selected files.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
