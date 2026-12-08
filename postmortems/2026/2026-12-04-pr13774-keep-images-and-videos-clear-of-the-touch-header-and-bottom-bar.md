---
pr: 13774
title: "fix(files): keep images and videos clear of the touch header and bottom bar"
date: 2026-12-04
area: "files"
crates: []
paths:
  - "apps/web/src/features/block-image/browser-test/main.tsx"
  - "apps/web/src/features/block-image/browser-test/touch-pane.browser.e2e.ts"
  - "apps/web/src/features/block-image/component/ImageContent.tsx"
  - "apps/web/src/features/block-video/AGENTS.md"
  - "apps/web/src/features/block-video/browser-test/README.md"
  - "apps/web/src/features/block-video/browser-test/fixture.tsx"
  - "apps/web/src/features/block-video/browser-test/video-review.browser.e2e.ts"
  - "apps/web/src/features/block-video/views/mobile/video-review.tsx"
  - "docs/agent-guide/files.md"
  - "postmortems/2026/2026-12-04-pr13774-keep-images-and-videos-clear-of-the-touch-header-and-bottom-bar.md"
severity: user-facing
source: written
---

# fix(files): keep images and videos clear of the touch header and bottom bar

[#13774](https://github.com/macro-inc/macro/pull/13774).

## Symptom

On a phone or tablet, an opened image or video drew from the top of the pane
to its bottom, under the floating header (name pill, Download, Info) and the
bottom tab bar. A tall image lost its top and bottom under them. A video's
frame started under the header, and its comment field sat under the tab bar,
where it took no tap. This happened in Drive, Home and CRM previews, and on
`/app/image` and `/app/video`.

## Root cause

On touch, the pane's header and the app's bottom bar float over content, and
their heights are reserved as `--mobile-content-inset-top` and
`--mobile-content-inset-bottom`. Each view clears them itself. The pinch-zoom
image (`ImageContent`) and the phone video review (`MobileVideoReview`) were
built full-frame and never read the insets, and none of their hosts pads for
them.

## Fix

Both touch views pad by the two insets and zero them for their contents, the
convention of the Word editor and Drive's PDF view. Every host gets the
padding once. The image's zoom container sits inside the padding, so its fit,
pinch and pan bounds follow the space between the bars.

## How it was found

Dev verification of the touch header over Drive's other file views, while
fixing Drive's PDF toolbar.

## Prevention

The image block's browser suite (`touch-pane`) puts a tall image in a pane
under a floating header and bottom bar, on a phone and a tablet. It must fill
exactly the space between them; on the previous layout it fills the whole
pane. The video block's phone test (`?pane`) requires the player at the
header's bottom and the comments panel above the bar, with the Play control
and the comment field taking taps. On the previous layout the player starts
at 0, and the bar intercepts the tap on the comment field.

## Prior art

- [#13766](https://github.com/macro-inc/macro/pull/13766) and
  [#13750](https://github.com/macro-inc/macro/pull/13750): Drive's PDF view
  and the Word editor pad by the inset and zero it for nested views; the same
  convention here.
- [#9346](https://github.com/macro-inc/macro/pull/9346): built the touch
  pinch-zoom image full-frame; the inset has to bound its fit and pan, not
  only pad it.
- [#12566](https://github.com/macro-inc/macro/pull/12566): added the phone
  video review and its comment field without the insets.
- [#4479](https://github.com/macro-inc/macro/pull/4479): call controls sat
  under the tab bar until the root padded by `--mobile-content-inset-bottom`.
- [#8766](https://github.com/macro-inc/macro/pull/8766): a view cleared the
  status bar but not the floating header; the fix padded by the content inset
  and reset it for children.
- [#13085](https://github.com/macro-inc/macro/pull/13085): tablets get the
  floating bottom bar too, so the fix keys on touch, not phone width.
