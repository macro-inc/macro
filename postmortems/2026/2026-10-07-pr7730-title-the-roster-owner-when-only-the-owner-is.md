---
pr: 7730
title: "fix(share): title the roster Owner when only the owner is listed"
date: 2026-10-07
area: "share"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(share): title the roster Owner when only the owner is listed

[#7730](https://github.com/macro-inc/macro/pull/7730), merged 2026-10-07.

## Symptom

The share dialog could title an owner-only roster as a list of people with access. The
mobile drawer also called that view People.

## Root cause

The roster headings were fixed even when the viewer could see only the owner and had no
direct-share rows or channel recipients.

## Fix

`apps/web/src/lib/core/component/TopBar/ShareButton.tsx` computes whether the visible
roster contains only the owner. It uses Owner for the desktop roster and mobile tab in
that case.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx` covers owner-only and
visible-recipient headings on desktop and mobile.

## Prior art

None found.
