---
pr: 8009
title: "fix(marketing): open the booking dialog for links with tracking parameters"
date: 2026-10-13
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx"
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.tsx"
severity: user-facing
source: backfilled
---

# fix(marketing): open the booking dialog for links with tracking parameters

[#8009](https://github.com/macro-inc/macro/pull/8009), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #7991. On the deployed dev site, clicking "Talk to us" opened the booking page in a new tab instead of the booking dialog.

Google's tag appends a cross-domain parameter (`?_gl=...`) to the demo link as it is pressed. The dialog only opened for a link whose address matched the booking URL exactly, so the changed link was left to the browser. Dev shows it because `dev.macro.com` links to `macro.com`; on production the link is same-domain, so the tag should leave it alone, but the exact match was fragile either way.

The dialog now compares the link without its query string.

## How it was found

_not recorded_

## Prevention

- New test: a demo link carrying a tracking parameter opens the dialog.
- Website checks: type-check, standalone rule, 317 tests pass.
- Real browser on the local preview: a click on a link with `?_gl=...` opens the dialog and shows the booking page; no new tab.
- On dev before the fix, also confirmed the rest of #7991 works once deployed: `/app/book/*` and `/app/booking/*` send `X-Frame-Options: SAMEORIGIN`, the rest of `/app` still sends `DENY`, and the dialog frames the booking page.

Not tested: the fix on a deployed site (dev picks it up when this merges).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
