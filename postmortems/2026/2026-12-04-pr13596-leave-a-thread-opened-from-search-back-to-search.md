---
pr: 13596
title: "fix(mail): leave a thread opened from Search back to Search"
date: 2026-12-04
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/block-email/EmailThreadHostView.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.test.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/views/email-detail.tsx"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-04-pr13596-leave-a-thread-opened-from-search-back-to-search.md"
severity: user-facing
source: written
---

# fix(mail): leave a thread opened from Search back to Search

[#13596](https://github.com/macro-inc/macro/pull/13596), merged 2026-12-04.

## Symptom

Trashing or marking unread an email thread opened from Search, or closing it,
opened the Mail list instead of returning to Search, and its j/k and Done
stepped through Mail's list, so the person landed in Mail.

## Root cause

`EmailDetailView` treated every thread as part of Mail's list. Trash, Mark
unread, Close and an offline send called `closeThread`, which opens the Mail
list, and the view always handed the thread Mail's list navigation. Only the
back arrow and Escape (#13521) looked at where the thread came from.

## Fix

A thread is reached from Mail when Mail's list opened it (`openedFromList`,
which survives the reading pane's cursor replacing Mail's history entry), its
split showed Mail before it, or nothing came before it. Only such a thread gets
Mail's list navigation and closes to the list. Any other thread steps back
through its split's history on every exit, on desktop and phone.
`EmailThreadHostView` merges the host with `mergeProps` so its list navigation
stays live instead of being copied at mount.

## How it was found

Found while verifying #13500 on its preview, after trashing a mail opened from Search.

## Prevention

`EmailDetailView.test.tsx` covers a thread from Search on desktop and phone
(every exit steps back, no list navigation), a thread from Mail (walks the list,
closes to it), and a reading-pane thread whose Mail entry was replaced. They
fail without the change.

## Prior art

- #13521 made the back arrow and Escape step back through history for a thread
  not reached from Mail; this extends that rule to the other exits.
- #13237 returns the list the keyboard after Trash in the reading pane; that
  still applies only when the thread closes to Mail's list.
- #7032 made Escape close a thread to the list it came from.
