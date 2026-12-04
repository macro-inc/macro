---
pr: 7761
title: "fix(channels): make, channels, calls, emails use a very muted blue"
date: 2026-10-08
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors/entity-icon.tsx"
  - "apps/web/src/index.css"
severity: user-facing
source: enriched
---

# fix(channels): make, channels, calls, emails use a very muted blue

[#7761](https://github.com/macro-inc/macro/pull/7761), merged 2026-10-08.

## Symptom

Channel, call and email icons used inconsistent communication colors.

## Root cause

The communication token was saturated blue, while email still used the main ink token in `index.css`.

## Fix

Blend the communication token with muted ink and use it for email. Forward the icon theme through `features/entity/extractors/entity-icon.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
