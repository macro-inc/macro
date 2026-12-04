---
pr: 11499
title: "fix(calls): keep iOS quick calls and meeting links alive in the background"
date: 2026-12-03
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/CallSessionController.ts"
  - "apps/web/src/features/channel/Call/native-call-key.ts"
  - "apps/web/src/features/channel/Call/native-call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/native-call-platform.ts"
  - "apps/web/src/features/channel/Call/primitives/use-active-call-companion.ts"
  - "apps/web/src/features/channel/Call/tests/active-call-companion-orphan.test.ts"
  - "apps/web/src/features/channel/Call/tests/call-session-controller.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-call-lifecycle.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-call-platform.test.ts"
  - "apps/web/src/features/channel/Call/tests/native-meeting-drawer.test.ts"
  - "apps/web/src/features/channel/Call/use-callkit.ts"
  - "apps/web/src/features/meetings/components/native-media-note.tsx"
  - "apps/web/src/features/meetings/context/meeting-session.ts"
  - "apps/web/src/features/meetings/core/meeting-media-path.test.ts"
  - "apps/web/src/features/meetings/core/meeting-media-path.ts"
  - "apps/web/src/features/meetings/meeting-route.tsx"
  - "apps/web/src/features/meetings/native-meeting-return.ts"
  - "apps/web/src/features/meetings/new-meeting-route.tsx"
  - "apps/web/src/features/meetings/primitives/meeting-session-owner.ts"
  - "apps/web/src/features/meetings/primitives/meeting-session.test.ts"
  - "apps/web/src/features/meetings/primitives/meeting-session.ts"
  - "apps/web/src/features/meetings/primitives/new-meeting.test.ts"
  - "apps/web/src/features/meetings/views/meeting-page-auth.test.tsx"
  - "apps/web/src/features/meetings/views/meeting-page.tsx"
  - "apps/web/src/features/meetings/views/native-meeting-call.tsx"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: enriched
---

# fix(calls): keep iOS quick calls and meeting links alive in the background

[#11499](https://github.com/macro-inc/macro/pull/11499), merged 2026-12-03.

## Symptom

iOS quick calls and unlinked meeting calls could disconnect when the app entered the background.

## Root cause

Those meeting joins used the JavaScript LiveKit controller in the webview rather than the native media path used for channel calls.

## Fix

Eligible signed-in iOS meetings use the native CallKit and LiveKit session behind `ENABLE_CALLKIT`. A meeting-specific session key prevents the channel lifecycle from treating it as a channel call.

## How it was found

Production call spans showed that iOS webview media connections belonged to meeting joins.

## Prevention

`meeting-media-path.test.ts`, `meeting-page-auth.test.tsx`, `call-session-controller.test.ts`, and `native-meeting-drawer.test.ts` cover media selection and native lifecycle.

## Prior art

None found.
