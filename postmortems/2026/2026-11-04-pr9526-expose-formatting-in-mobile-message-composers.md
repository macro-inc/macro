---
pr: 9526
title: "fix(channels): expose formatting in mobile message composers"
date: 2026-11-04
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/InlineMessageEditor.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/ComposerAddMenu.tsx"
  - "apps/web/src/features/channel/Input/FormatButtons.tsx"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/formatting.browser.e2e.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/channel-composer.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): expose formatting in mobile message composers

[#9526](https://github.com/macro-inc/macro/pull/9526), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Mobile channel composers had no way to open the formatting ribbon, so formatting such as strikethrough could not be removed while editing a message.

## Fix

- Add **Format text** beneath **Mention** in the mobile add drawer to toggle the existing formatting ribbon.
- Expose the same drawer in mobile message and reply edits.
- Keep ribbon controls reachable with horizontal scrolling and preserve the editor selection when applying formatting.
- Route the add-menu labels and accessible names through the translation catalog.
- Update the channel guide and cover partial-selection preservation, ribbon-padding taps, and saving the edit on phones.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/draft.tsx`
- `apps/web/src/features/channel/Input/browser-test/formatting.browser.e2e.ts`

## Prior art

_not recorded_
