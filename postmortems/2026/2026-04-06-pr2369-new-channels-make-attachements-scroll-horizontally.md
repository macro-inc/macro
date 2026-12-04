---
pr: 2369
title: "fix[new-channels]: make attachements scroll horizontally"
date: 2026-04-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: enriched
---

# fix[new-channels]: make attachements scroll horizontally

[#2369](https://github.com/macro-inc/macro/pull/2369), merged 2026-04-06.

## Symptom

Channel attachments could push the mobile input past the available width.

## Root cause

The mobile input style in `index.css` did not cap its width at the container width.

## Fix

Set `max-width: 100%` on the mobile input so attachment content can overflow inside it. Set the new-channel feature override to true in `featureFlags.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
