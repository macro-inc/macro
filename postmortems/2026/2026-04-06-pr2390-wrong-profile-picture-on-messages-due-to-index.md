---
pr: 2390
title: "fix(email): wrong profile picture on messages due to Index reuse"
date: 2026-04-06
area: "email"
crates: []
paths:
  - "js/app/packages/core/component/UserIcon.tsx"
severity: user-facing
source: backfilled
---

# fix(email): wrong profile picture on messages due to Index reuse

[#2390](https://github.com/macro-inc/macro/pull/2390), merged 2026-04-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- `useProfilePictureUrl` captures the sender ID at component creation time, but `<Index>` in `MessageList` reuses component instances when the message list updates (new message arrives, pagination, etc.), causing `ProfilePicture` to display a stale sender's photo
- Fixed by adding `keyed` to the `<Match>` blocks in `UserIcon`, which forces `ProfilePicture` to recreate whenever the ID value changes (not just its truthiness)

## How it was found

_not recorded_

## Prevention

- [ ] Open an email thread with multiple senders
- [ ] Verify each message shows the correct sender's profile picture
- [ ] Send/receive a new message in the thread and verify avatars remain correct
- [ ] Collapse and expand messages — avatars should stay correct

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
