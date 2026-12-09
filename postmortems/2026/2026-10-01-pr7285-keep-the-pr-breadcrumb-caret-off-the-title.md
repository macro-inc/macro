---
pr: 7285
title: "fix(web): keep the PR breadcrumb caret off the title"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.test.tsx"
  - "apps/web/src/components/view-shell/ViewBreadcrumbs.tsx"
severity: user-facing
source: enriched
---

# fix(web): keep the PR breadcrumb caret off the title

[#7285](https://github.com/macro-inc/macro/pull/7285), merged 2026-10-01.

## Symptom

On a narrow Reviews header, the breadcrumb caret overlapped the Involving Me label and merge icon.

## Root cause

The return crumb put its flex sizing class on the button even though the tooltip trigger was the flex item.

## Fix

In `ViewBreadcrumbs.tsx`, the tooltip trigger receives the crumb's sizing classes. The return crumb keeps its width and the pull request title truncates.

## How it was found

A headless layout check measured a 12 px overlap before the fix.

## Prevention

`components/view-shell/ViewBreadcrumbs.test.tsx` checks the class on the tooltip trigger.

## Prior art

None found.
