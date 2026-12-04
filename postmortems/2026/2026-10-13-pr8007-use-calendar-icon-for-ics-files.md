---
pr: 8007
title: "fix(icons): use calendar icon for ICS files"
date: 2026-10-13
area: "icons"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/EntityIcon.tsx"
severity: user-facing
source: backfilled
---

# fix(icons): use calendar icon for ICS files

[#8007](https://github.com/macro-inc/macro/pull/8007), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar invites such as `invite.ics` currently display the unknown-file icon. Map ICS files to the existing calendar icon in the shared icon resolver, covering email attachment pills and document icons in both regular and bold weights. File-opening behavior is unchanged.

## How it was found

_not recorded_

## Prevention

- 47 existing tests passed across shared entity icons, entity extractors, and email attachment pills.
- `just check` passed.
- Verified the real attachment component in a Chromium browser with `text/calendar`, plus document and bold calendar icons.

## Prior art

_not recorded_
