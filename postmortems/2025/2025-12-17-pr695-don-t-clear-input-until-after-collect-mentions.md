---
pr: 695
title: "fix(channel): don't clear input until after collect mentions"
date: 2025-12-17
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/BaseInput.tsx"
severity: user-facing
source: enriched
---

# fix(channel): don't clear input until after collect mentions

[#695](https://github.com/macro-inc/macro/pull/695), merged 2025-12-17.

## Symptom

Outgoing channel messages could lose their mention metadata.

## Root cause

`BaseInput` in `js/app/packages/block-channel/component/BaseInput.tsx` cleared the editor before gathering its mentions.

## Fix

The send handler collects mention data before clearing the Markdown editor. It restores focus after the clear.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
