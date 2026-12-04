---
pr: 10515
title: "fix(desktop): open the channel file picker without a type filter"
date: 2026-11-12
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/InputActions.tsx"
  - "apps/web/src/features/channel/Input/accepted-file-types.ts"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/attach.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/tests/attach-files-action.test.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): open the channel file picker without a type filter

[#10515](https://github.com/macro-inc/macro/pull/10515), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In the macOS desktop app (Chromium), attaching files through the channel composer's file picker does nothing. PNG, PDF and Markdown all fail the same way. The agent composer's picker works in the same app, and channel attach works on web.

Every step after the pick is shared between the two composers. Images take the same static upload in both, and channel messages with attachments still get sent from the desktop app, through paste and drop. The only difference in the pick itself is that the channel picker sets `accept` to the channel's extension list (`CHANNEL_FILE_PICKER_ACCEPT`), and the agent picker passes `accept={null}`. The problem also started with the macOS app's switch to Chromium (late October), and the picker code was unchanged then. Current `main` still sets the filter, so the old frontend bundle the desktop app is running (OTA updates are broken) is not why the bug persists.

## Fix

- `channelFilePickerAccept()` returns no filter in the desktop app and the channel extension list everywhere else. The add menu's picker in `ChannelInput` and the default `AttachFilesAction` use it, and that default covers draft and inline edit composers.
- `AttachFilesAction` gets a small `setFilePickerAccept` helper, so the Upload button removes the attribute instead of writing `"undefined"` after Photos has set `image/*`.
- In the desktop app, picked files go unfiltered, the same as drops and pastes into the composer always have. The upload paths already take any file.
- Docs: `apps/web/AGENTS.md` and the channel composer browser-test README.

## How it was found

_not recorded_

## Prevention

Verified on Linux:
- New unit tests (`attach-files-action.test.tsx`). In a browser, the default picker keeps the channel filter. In the desktop app it has none, including Upload after Photos. They failed before the fix.
- New Playwright cases in `browser-test/attach.browser.e2e.ts` drive the real `ChannelInput` add menu, with the Tauri bridge stubbed as macOS. They check that a desktop browser's picker keeps the filter and the desktop app's has none. The desktop-app case failed before the fix. The existing phone and iOS cases still pass.
- `just check`, `bun run check` (tsc) and `vitest src/features/channel/Input` (75 tests) pass.

Not verified:
- I could not build or run the macOS Chromium desktop app on this machine, so it is unconfirmed that the macOS open panel now lets files be picked and attached. Chromium's source does not explain why the filter breaks the panel there. The cause is inferred from the difference between the two composers, not reproduced. Please try a PNG, a PDF and an `.md` file from the channel `+` → Attach files in a desktop build before merging.
- Pickers outside the channel composer that also set `accept` are unchanged: external chats (their MIME list), the agent composer's Photos item (`image/*`), the AI chat input's extension list, and discussion image inputs. If the desktop app's panel breaks on any `accept`, not just long extension lists, those have the same problem and need the same change.

## Prior art

_not recorded_
