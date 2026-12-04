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
source: enriched
---

# fix(channels): expose formatting in mobile message composers

[#9526](https://github.com/macro-inc/macro/pull/9526), merged 2026-11-04.

## Symptom

Mobile users could not open the channel formatting ribbon to remove formatting while editing a message.

## Root cause

The mobile add drawer omitted the formatter action and was missing from edit composers.

## Fix

Add Format text to the drawer and use it on mobile message and reply edits. Keep the ribbon scrollable and preserve the selection while applying formatting.

## How it was found

_not recorded_

## Prevention

Cover partial selections and saving edits in `apps/web/src/features/channel/Input/browser-test/formatting.browser.e2e.ts`.

## Prior art

None found.
