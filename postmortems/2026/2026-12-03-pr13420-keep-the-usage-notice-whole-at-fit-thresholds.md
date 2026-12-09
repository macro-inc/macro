---
pr: 13420
title: "fix(ai): keep the usage notice whole at fit thresholds"
date: 2026-12-03
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/features/usage/components/chat-usage-notice.tsx"
severity: user-facing
source: enriched
---

# fix(ai): keep the usage notice whole at fit thresholds

[#13420](https://github.com/macro-inc/macro/pull/13420), merged 2026-12-03.

## Symptom

At width thresholds, the usage notice could pick a form that overflowed fractionally, and screen readers could repeat its status.

## Root cause

The resize observer reported only rounded width changes while the fit check used the last unrounded sample. Each visual form could also update the live region.

## Fix

Reserve one pixel in the fit check and stretch the notice to measure the available parent width in `chat-usage-notice.tsx`. Use a single status for the full sentence.

## How it was found

Code review identified the observer rounding and status announcements.

## Prevention

No new regression test added.

## Prior art

- [#13382](https://github.com/macro-inc/macro/pull/13382): introduced the one-line usage notice fit behavior.
