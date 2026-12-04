---
pr: 12215
title: "fix(notification-sounds): unlock audio only while sounds are on"
date: 2026-11-30
area: "notification-sounds"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/call-sound-player.ts"
  - "apps/web/src/features/notification-sounds/browser-test/fixture.tsx"
  - "apps/web/src/features/notification-sounds/browser-test/notification-sounds.browser.e2e.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-player.test.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-player.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-settings.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-unlock.test.ts"
  - "apps/web/src/features/notification-sounds/primitives/sound-unlock.ts"
  - "apps/web/src/features/notification-sounds/use-notification-sounds.test.ts"
  - "apps/web/src/features/notification-sounds/use-notification-sounds.ts"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notification-sounds): unlock audio only while sounds are on

[#12215](https://github.com/macro-inc/macro/pull/12215), merged 2026-11-30.

## Symptom

After a tap, an iOS app could keep a browser audio session active in the background even
with notification sounds off and no call underway.

## Root cause

Trusted taps unlocked both sound players unconditionally, and their audio contexts were
never suspended. WebKit kept a running context active when the app went into the
background.

## Fix

`apps/web/src/features/notification-sounds/primitives/sound-player.ts` suspends an idle
context when sounds are unwanted or the page is hidden. The unlock helper only unlocks
for enabled cues, and `apps/web/src/features/channel/Call/call-sound-player.ts` gates
browser call cues on call activity while native calls manage their own audio.

## How it was found

iOS media logs showed WebKit skipping the interruption for a running audio context.

## Prevention

`apps/web/src/features/notification-sounds/primitives/sound-player.test.ts` and
`sound-unlock.test.ts` cover lifecycle and unlock gating. The notification sound hook
and browser tests cover settings and interaction.

## Prior art

None found.
