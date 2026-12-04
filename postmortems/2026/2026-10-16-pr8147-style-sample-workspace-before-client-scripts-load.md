---
pr: 8147
title: "fix(marketing): style sample workspace before client scripts load"
date: 2026-10-16
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/verifyDemo.ts"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "apps/marketing/vite.prerender.config.ts"
severity: user-facing
source: backfilled
---

# fix(marketing): style sample workspace before client scripts load

[#8147](https://github.com/macro-inc/macro/pull/8147), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Safari can be left displaying the prerendered sample workspace when its iframe fails to boot. The prerender build skipped Tailwind, so that HTML had native buttons, oversized avatars, and broken navigation. The lazy-frame startup fix in #8105 is merged but was not included in the last production release.

## Fix

- Compile the frozen website utilities in the prerender build as well as the client build.
- Apply the cream palette from the HTML bootstrap before route code runs.
- Verify the demo's palette, controls, icons, avatars, and responsive layout with client scripts blocked; exercise homepage iframe navigation and carousel switching.
- Update the marketing README with the Safari iframe constraint and build checks.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
