---
pr: 14237
title: "fix(pptx): name the equation menu by its caption and space the Transitions checkboxes"
date: 2026-12-06
area: "pptx"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pptx/components/ribbon/insert-tab.tsx"
  - "apps/web/src/features/block-pptx/components/ribbon/other-tabs.tsx"
  - "postmortems/2026/2026-12-06-pr14237-name-the-equation-menu-by-its-caption-and-space-the-transitions-checkboxes.md"
severity: user-facing
source: written
---

# fix(pptx): name the equation menu by its caption and space the Transitions checkboxes

[#14237](https://github.com/macro-inc/macro/pull/14237).

## Symptom

`pptx-a11y.browser.e2e.ts` failed on main in both themes. axe reported label-content-name-mismatch on Insert ▸ Equation's menu button and target-size on the Transitions tab's On Mouse Click and After checkboxes. A speech user saying "click Equation" could not reach the menu, and the checkboxes were small targets packed close together.

## Root cause

The classic ribbon (#14029) shows a split button's caption on its menu half, but the Equation menu kept its older name, "Built-in equations". axe matches whole words, so the name did not contain the caption "Equation". The Advance Slide checkboxes are native 13px inputs in rows with no minimum height, so their 24px target circles overlapped. The axe test (#14092) landed after both, so nothing checked them before.

## Fix

The menu is named "Built-in equation", which contains its caption. Each checkbox row is at least 24px tall, so the two targets are 24px apart.

## How it was found

Running the axe suite on main before it is enabled in Main Tests.

## Prevention

The axe suite checks every ribbon tab in both themes; once Main Tests runs it, a name that drops its caption or a crowded small target fails main. Name a split button's menu with words that include its caption.

## Prior art

None found for these axe rules. [#13065](https://github.com/macro-inc/macro/pull/13065) named icon-only buttons after their tooltips: names should match what users see.
