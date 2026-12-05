---
pr: 14115
title: "fix(email): keep a newer reply open when undoing a send"
date: 2026-12-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/browser-test/sent-reply.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/sent-reply.tsx"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): keep a newer reply open when undoing a send

[#14115](https://github.com/macro-inc/macro/pull/14115).

## Symptom

Undo could briefly replace an open newer reply with the cancelled reply and
omit the notice that it kept the newer reply. The newer text reappeared after
its draft save completed.

## Root cause

When Undo removed the optimistic sent card, the original message became last.
The last-card render condition ignored the open state set by that card's Reply
action. If the newer draft had yet to save, the editor unmounted before Undo
could notify it.

## Fix

Use the same per-message open state for the desktop reply editor at every
position in the thread.

## How it was found

The failed browser trace showed the earlier reply replacing the newer editor
before the newer draft save returned. Removing the sent card while the newer
editor had focus reproduced the unmount on demand.

## Prevention

The sent-reply browser fixture checks that the same editor keeps focus and
accepts more typing when the card below it disappears. The email end-to-end
test checks the notice, both saved drafts, and the body after reload.

## Prior art

- [#11324](https://github.com/macro-inc/macro/pull/11324) preserved both draft
  identities and added the notice when Undo keeps a newer reply.
- [#11379](https://github.com/macro-inc/macro/pull/11379) kept scheduled Undo
  from showing that notice when no newer reply exists.
- [#13207](https://github.com/macro-inc/macro/pull/13207) attached the bottom
  reply's open state to its message when a newer card arrived.
- [#13335](https://github.com/macro-inc/macro/pull/13335) kept an active editor
  mounted when the server's card replaced an optimistic send.
