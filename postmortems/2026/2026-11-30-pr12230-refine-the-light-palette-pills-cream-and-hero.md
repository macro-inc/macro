---
pr: 12230
title: "fix(website): refine the light palette: pills, cream and hero previews"
date: 2026-11-30
area: "website"
crates:
  - "marketing"
paths:
  - "apps/marketing/README.md"
  - "apps/marketing/index.html"
  - "apps/marketing/public/video/tutorials/agents-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/calendar-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/calls-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/chat-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/crm-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/docs-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/drive-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/github-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/home-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/mail-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/scheduling-preview-light.jpg"
  - "apps/marketing/public/video/tutorials/tasks-preview-light.jpg"
  - "apps/marketing/scripts/verifyDemo.ts"
  - "apps/marketing/scripts/verifyHomepage.ts"
  - "apps/marketing/src/app/routes/RoutePricing.css"
  - "apps/marketing/src/app/routes/partners-hero.css"
  - "apps/marketing/src/assets/homepage/agents-light.webp"
  - "apps/marketing/src/assets/homepage/calendar-light.webp"
  - "apps/marketing/src/assets/homepage/call-light.webp"
  - "apps/marketing/src/assets/homepage/calls-light.webp"
  - "apps/marketing/src/assets/homepage/chat-light.webp"
  - "apps/marketing/src/assets/homepage/chat-thread-light.webp"
  - "apps/marketing/src/assets/homepage/crm-board-light.webp"
  - "apps/marketing/src/assets/homepage/crm-light.webp"
  - "apps/marketing/src/assets/homepage/docs-light.webp"
  - "apps/marketing/src/assets/homepage/docs-split-light.webp"
  - "apps/marketing/src/assets/homepage/home-light.webp"
  - "apps/marketing/src/assets/homepage/inbox-light.webp"
  - "apps/marketing/src/assets/homepage/mail-light.webp"
  - "apps/marketing/src/assets/homepage/mail-thread-light.webp"
  - "apps/marketing/src/assets/homepage/pull-request-light.webp"
  - "apps/marketing/src/assets/homepage/tasks-board-light.webp"
  - "apps/marketing/src/assets/homepage/tasks-light.webp"
  - "apps/marketing/src/features/documentation/components/documentation-navigation.css"
  - "apps/marketing/src/features/marketing/components/benefits/benefit-page.css"
  - "apps/marketing/src/features/marketing/components/homepage/homepage-screen.css"
  - "apps/marketing/src/features/marketing/components/homepage/homepage-sections.css"
  - "apps/marketing/src/features/marketing/components/homepage/macro-homepage.css"
  - "apps/marketing/src/features/marketing/components/page-aura.css"
  - "apps/marketing/src/features/marketing/components/tutorial-video-embed.css"
  - "apps/marketing/src/features/setup/cream-preview.css"
  - "apps/marketing/src/features/setup/sitePalette.test.ts"
  - "apps/marketing/src/features/setup/sitePalette.ts"
  - "apps/marketing/start.html"
severity: user-facing
source: backfilled
---

# fix(website): refine the light palette: pills, cream and hero previews

[#12230](https://github.com/macro-inc/macro/pull/12230), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Follow-ups to the website's light palette, from looking at it in a browser:

- The "Watch" and "Learn about" pills over each homepage app window stayed dark glass with white text, on what is now a pale window.
- The cream page read too yellow next to the brand artwork, and on product pages the module's color wash pulled it further off: beside the Email hero the page measured `#f3ebe4`, pinker than the page color itself.
- A product page's light hero preview kept the dark video frame's placement and ran off the left edge, cutting the app's sidebar.
- Where a light app window met a frame's rounded corner, the darker layers under it showed as a thin colored arc.

## Fix

- **Homepage pills** (`homepage-screen.css`, `cream-preview.css`): the pills' fill, edge, shadow and inks are tokens on the frame. Dark values are unchanged. On cream they are light glass (`--color-surface-2` at 90%) with ink text, an ink hairline and a soft shadow, with a brighter fill and stronger edge on hover and an ink focus ring. Ink on the pill is above 12:1 and the muted length and arrow above 5.5:1, including over the darkest wallpaper.
- **Hero play pill** (`tutorial-video-embed.css`): it was already light on the light palette, drawn with fixed whites. It now uses the same light glass as the homepage pills, from the same tokens.
- **Cream page**: `#f5f1e8` becomes `#f3efe8` in the palette module, both first-paint scripts, the theme-color meta, the cream stylesheet (including the vignette's alpha variants), the homepage's light values, the sidebar and the build checks. Surfaces, edges, bubbles and glass fills derived from the page shift by the same two steps of red and green; the two near-white ones are clamped to neutral rather than turning cool. Inks are unchanged; the muted label ink measures 4.9:1 on the new page.
- **Page aura**: the per-page color wash and the homepage's section ovals take their strength from tokens. Dark keeps its values; cream keeps a trace (wash 0.65 to 0.15, homepage 0.25 to 0.06, oval tint 12% to 4%, oval dots 16% to 10%). Beside the Email hero the page now measures within three steps of `#f3efe8`.
- **Light hero previews**: the whole window shows, with wallpaper margins as wide as the stage's corner radius on both sides, running off the bottom only. That also keeps the light window off the rounded corners.
- **Corner hairline on homepage frames**: on cream the frame is clipped once as a group (`clip-path: border-box`) instead of layer by layer, which removes the arc. Dark keeps its rendering, where a dark window hides the same edge.
- **Light captures re-captured** on the new cream with `scripts/capture-light-screens.mjs`: all 17 homepage windows and the 12 tutorial previews it produces. The Teams & Admin light preview is not from that script and has a neutral white page, so it is untouched.
- **Contrast on cream**: a block-colored mention in the benefit graphics and the label of the dark pill over the pricing video were under 4.5:1 and are fixed. That pill's hairline is white again, since the pill is dark on both palettes.
- **README**: the new page color, the aura tokens, the pill tokens, the light preview framing, and what the product-page screens need before they can have light versions.

Dark mode is unchanged: the homepage frames and pills at 1440 and 390 wide, and the Email hero, pricing and the Wall of Love at 1440, are pixel-identical to before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/setup/sitePalette.test.ts`

## Prior art

_not recorded_
