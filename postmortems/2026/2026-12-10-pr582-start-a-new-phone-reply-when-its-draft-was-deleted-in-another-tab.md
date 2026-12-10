---
pr: 582
title: "fix(email-thread): start a new phone reply when its draft was deleted in another tab"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
  - "apps/web/src/features/email-thread/views/mobile-email-compose.tsx"
  - "apps/web/tests/email-e2e/ways-thread-phone.spec.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr582-start-a-new-phone-reply-when-its-draft-was-deleted-in-another-tab.md"
severity: user-facing
source: written
---

# fix(email-thread): start a new phone reply when its draft was deleted in another tab

[#582](https://github.com/macro-inc/macro-internal/pull/582).

## Symptom

On a phone with the same thread open in two tabs, a reply deleted in one tab left the other tab's **Draft** card, but Reply on that message there opened the deleted text. Depending on timing, the composer then either closed with "This draft is no longer available." or got stuck on "Changes could not be saved on this device": its Retry did nothing, Back was blocked, and only Delete draft got out. The message also stayed expanded although its card was gone.

## Root cause

The thread keeps a draft that a later read drops, so that an open composer never collapses. [#570](https://github.com/macro-inc/macro-internal/pull/570) made the touch card leave by checking the thread source's set of drafts this device discarded, in any tab. It did not change two other readers of the same retained draft:

- the full-screen reply composer, which seeds from it when it opens;
- the touch message's expansion.

## Fix

While the phone composer is closed, it skips a draft whose id is in that set. A composer already open on that draft keeps it, so nothing remounts under the person typing, and its own server read decides what happens. On touch, a message no longer stays expanded for such a draft. Closing the composer sets its open state and message in one batch, so it never renders once with the draft dropped while it is closing.

## How it was found

Found by the review of #570, and reported as a follow-up there. A dev check after #570 shipped showed the stuck composer.

## Prevention

The two-tab phone test in `ways-thread-phone.spec.ts` now also taps Reply in the second tab and expects its editor to hold only the newly typed text. A browser run of main plus only that test failed at that assertion.

Prior art:

- [#570](https://github.com/macro-inc/macro-internal/pull/570) is the card half of this bug. Its lesson applies here: key by the draft's own id, never by message.
- [#563](https://github.com/macro-inc/macro-internal/pull/563) made the composer reopen a copy whose discard the server refused. That draft is released from the discarded set, so Reply still seeds it.
