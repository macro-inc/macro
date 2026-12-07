---
pr: 8174
title: "fix(layout): coalesce split resizing and prevent composer observer loops"
date: 2026-10-21
area: "layout"
crates:
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/create-composer-layout.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/create-composer-layout.ts"
  - "apps/web/src/lib/core/component/Resize/Resize.test.tsx"
  - "apps/web/src/lib/core/component/Resize/Resize.tsx"
  - "apps/web/src/lib/core/component/Resize/browser-test/fixture.tsx"
  - "apps/web/src/lib/core/component/Resize/browser-test/index.html"
  - "apps/web/src/lib/core/component/Resize/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/Resize/browser-test/resize.browser.e2e.ts"
  - "apps/web/src/lib/core/component/Resize/browser-test/vite.config.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityData.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityError.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityResponse.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityResponses.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/TrialEligibility.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/DeviceRequest.md"
severity: user-facing
source: enriched
---

# fix(layout): coalesce split resizing and prevent composer observer loops

[#8174](https://github.com/macro-inc/macro/pull/8174), merged 2026-10-21.

## Symptom

Desktop split or window resizing could force repeated layout and trigger a
ResizeObserver loop when the composer wrapped.

## Root cause

`Gutter` applied each pointer move, and `createComposerLayout` could measure and resize
the composer during observer delivery.

## Fix

`apps/web/src/lib/core/component/Resize/Resize.tsx` applies drags once per animation
frame and commits the final pointer position on release.
`LexicalMarkdown/utils/create-composer-layout.ts` defers resize-driven measurement while
keeping draft edits measured before paint.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/Resize/Resize.test.tsx` and
`browser-test/resize.browser.e2e.ts` cover split drag and composer reflow.
`apps/web/src/lib/core/component/LexicalMarkdown/utils/create-composer-layout.test.ts`
tests coalesced resize measurements and immediate edits.

## Prior art

None found.
