---
pr: 14220
title: "fix(pptx): size the loading skeleton's ribbon from the ribbon's heights"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/components/pptx-skeleton.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/metrics.ts"
  - "apps/web/src/features/block-pptx/components/ribbon/ribbon.tsx"
  - "postmortems/2026/2026-12-06-pr14220-size-the-loading-skeletons-ribbon-from-the-ribbons-heights.md"
severity: user-facing
source: written
---

# fix(pptx): size the loading skeleton's ribbon from the ribbon's heights

[#14220](https://github.com/macro-inc/macro/pull/14220).

## Symptom

Opening a presentation, the slide jumped down and shrank when the editor replaced the loading skeleton, on desktop and phone. `pptx-loading.browser.e2e.ts` failed on main: the slide was 30px higher and wider in the skeleton than in the editor.

## Root cause

The skeleton (#14127, laid out to match the editor in #14128) hard-coded the ribbon's height as 73px, a 32px tab row plus a 40px command row. #14029 then made the ribbon PowerPoint's classic one, with a 100px command row. The two PRs were written in parallel; each passed its own tests, and the skeleton's copy of the height went stale once both were on main.

## Fix

`components/ribbon/metrics.ts` holds the tab row and command row heights. The ribbon sets its rows' heights from them, and the skeleton derives its ribbon height from them.

## How it was found

Running the block-pptx browser suites on main after the ribbon stack merged.

## Prevention

The skeleton no longer keeps its own copy of the ribbon's geometry. `pptx-loading.browser.e2e.ts` compares the skeleton's slide and thumbnail with the editor's; the block-pptx browser suites are not in PR CI, so run them when changing the ribbon or the skeleton.

## Prior art

- [#12538](https://github.com/macro-inc/macro/pull/12538): the Agenda skeleton measured its own layout and differed from the loaded rows; fixed by reusing the loaded view's geometry. Same lesson: one source of dimensions.
- [#13264](https://github.com/macro-inc/macro/pull/13264): separate parts each chose a height and the layout shifted between states; fixed with one shared layout cell.
- [#6235](https://github.com/macro-inc/macro/pull/6235): the activity skeleton keeps its geometry in a shared module rather than a copy.
