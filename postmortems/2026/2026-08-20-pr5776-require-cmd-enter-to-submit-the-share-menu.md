---
pr: 5776
title: "fix(share): require cmd+enter to submit the share menu"
date: 2026-08-20
area: "share"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
severity: user-facing
source: enriched
---

# fix(share): require cmd+enter to submit the share menu

[#5776](https://github.com/macro-inc/macro/pull/5776), merged 2026-08-20.

## Symptom

Pressing Enter in the share menu sent the share immediately and prevented adding a newline to the optional message.

## Root cause

`ForwardToChannel.tsx` overrode the Lexical composer's `onEnter` to call `handleSubmit()`.

## Fix

The component removes the Enter override so Lexical can insert a newline. It registers Command+Enter in the share menu's DOM hotkey scope, including when an input is focused.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
