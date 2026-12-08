---
pr: 2902
title: "fix(channel): link wrapping for long links"
date: 2026-04-27
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Message/Content.tsx"
severity: user-facing
source: enriched
---

# fix(channel): link wrapping for long links

[#2902](https://github.com/macro-inc/macro/pull/2902), merged 2026-04-27.

## Symptom

Long links could exceed the width available for a channel message.

## Root cause

The text container in `channel/Message/Content.tsx` enabled word breaking without capping its width.

## Fix

`Content` adds `max-w-full` alongside the existing wrap rules. This keeps text within the message width.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
