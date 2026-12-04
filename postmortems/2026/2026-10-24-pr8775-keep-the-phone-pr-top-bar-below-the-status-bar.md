---
pr: 8775
title: "fix(reviews): keep the phone PR top bar below the status bar"
date: 2026-10-24
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsPrDetail.tsx"
severity: user-facing
source: backfilled
---

# fix(reviews): keep the phone PR top bar below the status bar

[#8775](https://github.com/macro-inc/macro/pull/8775), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

On iOS the pull request detail's top bar (Reviews breadcrumb, PR title, Share, Changes, and the details toggle) draws under the status bar, as reported in #bug-reports. On touch, `ViewShell.TopBar` is shown in flow at the top of the pane, but the PR hosts never reserved `--mobile-content-inset-top` for it. Tasks and Projects detail already reserve it through `EntityDetailTopBar`.

## Fix

- `ReviewsPrDetail` and `StandalonePrDetail`: on touch, the top bar pads by `--mobile-content-inset-top`, using the same classes as `EntityDetailTopBar`. That inset is the safe area plus any floating split header, so it also covers tablets and front panes. Desktop classes are unchanged.
- `PrDetailContent`: resets `--mobile-content-inset-top` to `0px` on touch, as the mobile layout rule requires below an in-flow header, so nested content can't reserve it a second time. The touch Changes pane sits outside this subtree and still pads by the full inset.
- The legacy `PrBlock` is unchanged. It only renders inside `PreviewFrame` (the desktop Home inline preview), which draws its own top bar above it.

Phone, 390×844 touch with a simulated 47px status bar (red band), before and after:

[Before: PR top bar under the status bar](https://cursor.com/agents/bc-0601a3ae-6d30-44c9-a5af-87d514f9635c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpr-phone-before.png) [After: PR top bar below the status bar](https://cursor.com/agents/bc-0601a3ae-6d30-44c9-a5af-87d514f9635c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpr-phone-after.png)

Tablet, touch with a 24px status bar:

[Tablet PR detail after](https://cursor.com/agents/bc-0601a3ae-6d30-44c9-a5af-87d514f9635c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fpr-tablet-after.png)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
