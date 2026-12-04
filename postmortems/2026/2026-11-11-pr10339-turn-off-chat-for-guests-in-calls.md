---
pr: 10339
title: "fix(calls): turn off chat for guests in calls"
date: 2026-11-11
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/meetings/meeting-route.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(calls): turn off chat for guests in calls

[#10339](https://github.com/macro-inc/macro/pull/10339), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Guests (not signed in) in quick and scheduled calls see member chat
messages as raw markup: a reply or a mention shows as
`<m-reply-target>{...}</m-reply-target>` and
`<m-document-mention>{...}</m-document-mention>` text. The guest chat
prints message content as plain text, so any member message with a
quote or mention is unreadable.

This turns guest chat off until it renders those messages correctly.

## Fix

- `meeting-route.tsx`: show chat only to signed-in participants and stop
  passing the guest chat session to `CallOverlay`. Guests get the
  existing no-chat panel: participants list, **Chat** tab disabled, no
  composer, and no guest chat requests.
- The guest chat implementation (`GuestCallChat`, its queries, and the
  backend endpoints) is left in place for the follow-up fix.
- `docs/agent-guide/channels.md`: describe the current guest behavior.

## How it was found

_not recorded_

## Prevention

- `just check`
- `vitest run src/features/meetings src/features/channel/Call/tests/call-overlay-muted.test.tsx`
  (147 passed; the overlay suite covers the `showChat={false}` panel)
- Not exercised in a browser.

## Prior art

_not recorded_
