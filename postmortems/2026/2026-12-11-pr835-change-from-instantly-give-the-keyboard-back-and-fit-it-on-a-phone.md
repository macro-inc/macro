---
pr: 835
title: "fix(email-compose): change From instantly, give the keyboard back and fit it on a phone"
date: 2026-12-11
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/from-inbox-selector.tsx"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-sender-readiness.test.ts"
  - "apps/web/src/features/settings/components/signature-workspace.tsx"
  - "apps/web/src/features/settings/email-settings.tsx"
  - "apps/web/tests/email-e2e/harness/states-compose.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/compose.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/settings.ts"
  - "apps/web/tests/email-e2e/states-compose-new.spec.ts"
  - "apps/web/tests/email-e2e/states-compose-phone.spec.ts"
  - "apps/web/tests/email-e2e/states-settings-signature.spec.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/settings.md"
  - "postmortems/2026/2026-12-11-pr835-change-from-instantly-give-the-keyboard-back-and-fit-it-on-a-phone.md"
severity: user-facing
source: written
---

# fix(email-compose): change From instantly, give the keyboard back and fit it on a phone

## Symptom

Picking any address in the composer's From menu locked the whole composer for the 2-4 s the draft save took against Gmail, even when the pick was another send-as address of the inbox the draft was already in. After a keyboard pick, the keyboard was on the page instead of on From. On a 390 px phone, a long "Name <address>" ran past the right edge in From and in its menu. Settings › Email › Signatures on a phone repeated "Update your signature on desktop." under the inbox and under every send-as alias.

## Root cause

`selectInbox` (new email) and `saveSelectedInbox` (reply) set `movingInbox` around every pick and awaited the draft save inside it. `movingInbox` disables the composer, and nothing distinguished a sender change within the draft's inbox, which needs only a save, from a move to another inbox. The lock also disabled the From trigger while the menu closed, and a browser refuses focus to a disabled button, so Kobalte's hand-back to the trigger did nothing. The trigger's `@ui` Tooltip wrapper had no `min-w-0`, the pill was `shrink-0` and the menu had no maximum width, so neither could shrink below its text. The desktop-only note was part of each signature preview, which every alias renders.

## Fix

A pick within the draft's inbox no longer locks: it sets the sender and queues a save like typed text, and only a move to another inbox still sets `movingInbox`. When the From menu closes on a disabled trigger, `FromInboxSelector` focuses From once it is enabled again, unless focus moved elsewhere. The trigger's wrapper and the pill can shrink, the menu is capped at the screen width, and its rows wrap so each address shows whole. On a phone, the Signatures section's description carries the desktop note once, and the previews no longer repeat it.

## How it was found

The dev walk of per-alias signatures (#743) on a 390 px phone and on desktop.

## Prevention

- Unit tests hold the draft save and pick another address of the same inbox, in the new-email and reply composers. They check the composer stays editable and the latest sender and text are saved. A failed same-inbox save shows one notice and no "Retry inbox change", which after a newer pick would put back the older address.
- Email e2e rows STC-988, STC-989 and STC-990 cover the browser side:
  - STC-988: the keyboard returns to From after a pick that moved the draft. jsdom focuses disabled buttons, which browsers refuse, so this check lives only in a browser.
  - STC-989: the unlocked alias pick.
  - STC-990: the phone layout, measured where the address text is laid out, because a truncated row clips its text without overflowing.
- STX-018 now counts the desktop note once with an alias listed.

## Prior art

- [2026-12-10-pr550-leave-the-keyboard-on-a-control-opened-right-after-undo.md](2026-12-10-pr550-leave-the-keyboard-on-a-control-opened-right-after-undo.md): a delayed focus hand-off took the keyboard from a control the user had just opened. The From refocus here runs only while focus is still on the page body.
- [2026-05-14-pr3273-mobile-overflow.md](2026-05-14-pr3273-mobile-overflow.md): content overflowed a phone because its wrapper could not shrink. The same missing `min-w-0` and maximum width are fixed here on the From control and its menu.
- [2026-10-29-pr8792-keep-draft-identity-after-a-from-switch-or-reload.md](2026-10-29-pr8792-keep-draft-identity-after-a-from-switch-or-reload.md): a From switch that moves the draft must adopt the destination's identity. The move path is unchanged here, and only same-inbox picks skip the lock.
