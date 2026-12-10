---
pr: 596
title: "fix(email-thread): show a newer reply's card after a discard"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-drafts.ts"
  - "apps/web/src/features/email-thread/queries/offline-reply.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/tests/email-e2e/ways-thread-phone.spec.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr596-show-a-newer-replys-card-after-a-discard.md"
severity: user-facing
source: written
---

# fix(email-thread): show a newer reply's card after a discard

[#596](https://github.com/macro-inc/macro-internal/pull/596).

## Symptom

A phone has the same thread open in two tabs. A reply is deleted in the first tab and a new reply is written in the second. The second tab showed the new reply's **Draft** card; the first showed none until reload. A desktop view that discarded a reply likewise hid any later draft on that message.

## Root cause

After a discard, the thread hid every draft on that message, except the drafts Draft reply wrote. It did this on purpose: the discarded draft can come back under an id the view never saw. That happens when a lagging read lists the server id of a copy discarded before its first save answered. The view had no way to tell such a draft from a genuinely newer one, so it hid both.

## Fix

The thread source lists the ids of each working copy this device holds, client handle and server id together, leaving out copies being discarded. After a discard, a draft held by such a copy shows unless any id of that copy was the one discarded. Drafts only the server knows stay hidden, as before.

## How it was found

A dev check of #570 in two phone tabs.

An independent review of the first version found one way it went wrong. With the draft queue off (no GraphQL cache), a discard deletes on the server alone, so the copy stays. The view had recorded only the client handle it showed, so the discarded draft came back under its server id. Checking every id of the copy closed it.

## Prevention

- `offline-reply.test.ts` shows a newer reply after a discard; it fails on main.
- `offline-reply.test.ts` also keeps a copy discarded with the queue off hidden under its server id.
- In the two-tab phone test in `ways-thread-phone.spec.ts`, the tab that deleted the first reply must show the second tab's new one. A browser run of main plus only that test failed at that assertion.

Prior art:

- [#509](https://github.com/macro-inc/macro-internal/pull/509) taught the thread source to hide drafts behind a pending discard, including unknown server drafts answering a never-synced copy's message. That is why a server-only draft still stays hidden here.
- [#563](https://github.com/macro-inc/macro-internal/pull/563) released a refused discard per view. Its phases are unchanged.
- [#570](https://github.com/macro-inc/macro-internal/pull/570) and [#582](https://github.com/macro-inc/macro-internal/pull/582) followed deletions across tabs by draft id. This fix takes the same id-based view for what may show after a discard.
