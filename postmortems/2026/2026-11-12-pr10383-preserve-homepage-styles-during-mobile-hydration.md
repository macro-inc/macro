---
pr: 10383
title: "fix(marketing): preserve homepage styles during mobile hydration"
date: 2026-11-12
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/scripts/prerender.ts"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/features/setup/Homepage.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): preserve homepage styles during mobile hydration

[#10383](https://github.com/macro-inc/macro/pull/10383), merged 2026-11-12.

## Symptom

On mobile, homepage hydration left text unstyled, expanded icons, and overlapped sections. The prerendered GitHub graphic could briefly appear full-width.

## Root cause

The layout switch unmounted shared styles and the prerendered head lacked lower-section stylesheet dependencies.

## Fix

Keep shared homepage styles mounted across responsive compositions in `Homepage.tsx`. Include the static lower-section CSS dependencies in the initial head in `prerender.ts`.

## How it was found

_not recorded_

## Prevention

`apps/marketing/scripts/verifyHomepage.ts` checks mobile styles and graphic sizing before and after hydration and supports WebKit.

## Prior art

- [#8147](https://github.com/macro-inc/macro/pull/8147): It addressed pre-script homepage styling.
- [#8523](https://github.com/macro-inc/macro/pull/8523): It ensured product page styling was present before first paint.
