---
pr: 10220
title: "fix(icons): remove interface icon motion"
date: 2026-11-10
area: "icons"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/sidebar-next/nav-glyph.tsx"
  - "apps/web/src/components/icon/system/IconSystemGallery.tsx"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/icon-motion.test.ts"
  - "apps/web/src/components/icon/system/icon-motion.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelSectionHeading.tsx"
  - "apps/web/src/features/entity/extractors-property/entity-key-properties.tsx"
  - "apps/web/src/features/onboarding/components/routine-suggestion-row.tsx"
  - "apps/web/src/features/property/extractors/PropertyEmpty.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/lib/core/component/TaskStatusIcon.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(icons): remove interface icon motion

[#10220](https://github.com/macro-inc/macro/pull/10220), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Interface icons scaled, turned, or lifted when their control was pressed, and the search, settings, and add icons also throbbed as the pointer moved over them. Icons should never animate on press or hover.

## Fix

- Delete the shared `icon-motion` module and its test, and stop installing it in the root frame.
- Remove the `data-icon-motion` opt-outs and `data-icon-motion-target` wrappers that only that module read, and the icon gallery copy that described the motion.
- Update the icon system README, the web agent guide, and the UI conventions guide: interface glyphs stay still on press and hover. Disclosure carets and loading spinners are unchanged.

Refs MACRO-5151

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/icon/system/icon-motion.test.ts`

## Prior art

_not recorded_
