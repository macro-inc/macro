---
pr: 14685
title: "fix(website): follow the OS color scheme on the marketing site"
date: 2026-12-07
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/index.html"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/app/main/App.tsx"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "apps/marketing/src/features/setup/preview.tsx"
  - "apps/marketing/src/features/setup/sitePalette.test.ts"
  - "apps/marketing/src/features/setup/sitePalette.ts"
  - "apps/marketing/start.html"
  - "postmortems/2026/2026-12-07-pr14685-follow-the-os-color-scheme-on-the-marketing-site.md"
severity: user-facing
source: written
---

# fix(website): follow the OS color scheme on the marketing site

[#14685](https://github.com/macro-inc/macro/pull/14685).

## Symptom

Switching the operating system to dark mode left the marketing site on the cream palette. Refresh stayed on cream. Only the theme toggle changed it.

## Root cause

`preferredPalette` in `apps/marketing/src/features/setup/sitePalette.ts` used a stored `macro-site-palette` value and otherwise defaulted to dark. It did not read `prefers-color-scheme`, and nothing re-applied the palette when that media query changed. The first-paint scripts in `index.html` and `start.html` used the same rule, so a refresh kept the stored cream choice. #12222 replaced the previous OS-following logic with that stored choice.

## Fix

The OS scheme is the default again: light is cream, dark is the dark palette. The toggle still stores a choice, stamped with `macro-site-palette-scheme` for the scheme it was made under, and that choice applies only while the OS scheme still matches. A legacy value with no scheme key does not override the OS. `?theme=` still pins a URL. Both site entries subscribe to scheme changes, and the first-paint scripts match `preferredPalette`.

## How it was found

A report that the marketing site stayed on cream after the OS switched to dark mode, including after refresh.

## Prevention

`sitePalette.test.ts` covers a light OS with no stored choice, a scheme mismatch, a missing scheme key, a matching override, a `?theme=` pin, and the first-paint scripts. The homepage verifier checks a light first paint and a live scheme change in both directions.

## Prior art

- [#7907](https://github.com/macro-inc/macro/pull/7907) `postmortems/2026/2026-10-12-pr7907-complete-cream-website-and-onboarding.md`: public pages stayed dark under a light system preference, so the site followed the OS.
- [#12222](https://github.com/macro-inc/macro/pull/12222): replaced that OS-following logic with a stored choice that ignores the system scheme.
