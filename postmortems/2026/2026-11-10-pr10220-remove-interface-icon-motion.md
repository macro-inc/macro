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
source: enriched
---

# fix(icons): remove interface icon motion

[#10220](https://github.com/macro-inc/macro/pull/10220), merged 2026-11-10.

## Symptom

Interface icons moved on hover or press, including scaling, rotating, or lifting.

## Root cause

The app root installed shared `installIconMotion` handling for interactive glyphs.

## Fix

Remove the installation from `Layout.tsx` and delete the shared icon-motion module and its attributes. Keep disclosure and spinner motion driven by their own state.

## How it was found

_not recorded_

## Prevention

The icon README and web guidance document that interface glyphs stay still on press and hover.

## Prior art

None found.
