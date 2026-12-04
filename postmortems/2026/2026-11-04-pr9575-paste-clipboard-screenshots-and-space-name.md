---
pr: 9575
title: "fix(web): paste clipboard screenshots and space name tooltips in Safari"
date: 2026-11-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventGuestsEditor.tsx"
  - "apps/web/src/features/command/CommandItem.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/lib/core/component/ForwardMessageComposer/browser-test/images.browser.e2e.ts"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/core/util/dataTransfer.ts"
  - "apps/web/src/lib/core/util/tests/data-transfer.test.ts"
severity: user-facing
source: enriched
---

# fix(web): paste clipboard screenshots and space name tooltips in Safari

[#9575](https://github.com/macro-inc/macro/pull/9575), merged 2026-11-04.

## Symptom

Safari could drop pasted screenshots and omit spacing between names and email addresses in its truncated-text tooltip.

## Root cause

WebKit exposed a file entry for clipboard-only data but failed to read it, after default paste was canceled. Tooltip text did not include CSS margins.

## Fix

Fall back to the clipboard file when reading the entry fails. Insert a literal en space in affected name-address rows so it survives tooltip rendering.

## How it was found

_not recorded_

## Prevention

Added clipboard transfer coverage in `lib/core/util/tests/data-transfer.test.ts`.

## Prior art

None found.
