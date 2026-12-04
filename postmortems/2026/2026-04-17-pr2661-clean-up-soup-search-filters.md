---
pr: 2661
title: "fix(filters): clean up soup/search filters"
date: 2026-04-17
area: "filters"
crates: []
paths:
  - "js/app/packages/app/component/SoupChatInput.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: backfilled
---

# fix(filters): clean up soup/search filters

[#2661](https://github.com/macro-inc/macro/pull/2661), merged 2026-04-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

some nit cleanups and also fixes an app crash bug for attaching a focus listener to an unavailable container ref (the container div lives inside Show when={!soup.previewEntity()}, so when a preview is active on first mount the div doesn't exist yet and onMount crashed trying to call addEventListener on an undefined ref )

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
