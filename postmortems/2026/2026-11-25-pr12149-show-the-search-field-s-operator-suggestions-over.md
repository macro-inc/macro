---
pr: 12149
title: "fix(search): show the Search field's operator suggestions over the header"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-suggestions.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/universal-input/browser-test/contact-directory-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(search): show the Search field's operator suggestions over the header

[#12149](https://github.com/macro-inc/macro/pull/12149), merged 2026-11-25.

## Symptom

Operator suggestions in the Search view could be invisible while keyboard selection still inserted them.

## Root cause

The suggestions rendered inside the split header's clipping boundary.

## Fix

Opt Search into `floatingSuggestions` so the portal anchors under the field. Keep inline suggestions in modal contexts and show the empty-field state for unsupported or incomplete operator-only searches.

## How it was found

_not recorded_

## Prevention

Cover portal behavior in `operator-suggestions.browser.e2e.ts` and query state in `soup-view-context.mount.test.tsx`.

## Prior art

None found.
