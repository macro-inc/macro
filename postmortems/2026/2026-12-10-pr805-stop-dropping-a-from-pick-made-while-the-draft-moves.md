---
pr: 805
title: "fix(email-compose): stop dropping a From pick made while the draft moves"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/from-inbox-selector.tsx"
  - "apps/web/src/features/email-compose/primitives/compose-view-state.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/rejected-draft-inbox-switch.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-recipients.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/tests/email-e2e/signature.spec.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-10-pr805-stop-dropping-a-from-pick-made-while-the-draft-moves.md"
severity: user-facing
source: written
---

# fix(email-compose): stop dropping a From pick made while the draft moves

[#805](https://github.com/macro-inc/macro-internal/pull/805).

## Symptom

After picking a From address in another inbox, a second pick made while the draft was still moving did nothing: the menu opened, the click closed it, and From kept the first pick. This happened even for another address of the inbox the draft had just moved to.

## Root cause

While the server finishes a move, the draft carries a `MOVE_` operation. `operationBlocksEditing` leaves editing open for it, so the composer's `disabled` stayed false and the From menu stayed usable. `operationBlocksInboxSwitch` is true for it, and `selectInbox` (new email) and `saveSelectedInbox` (reply) returned early on that for every pick, without feedback. The guard and the control's enabled state were decided in different places, and the guard treated a same-inbox sender change as an inbox switch.

## Fix

A pick within the draft's current inbox is refused only when editing is, so it applies during a move and is saved as the sender. Picks in other inboxes keep the existing rule, but both composers now expose `inboxSwitchBlocked`, and the From menu disables those rows while it holds, so a refused pick can no longer be made.

## How it was found

The browser test for per-alias signatures (#743) picked an alias of another inbox and then a second alias of that inbox. The second pick landed while the move was pending, and From stayed on the first.

## Prevention

`rejected-draft-inbox-switch.test.ts` picks another address of the draft's inbox during an unfinished move, for a new email and a reply, and checks the sender is applied and saved. It also checks `inboxSwitchBlocked` for each blocked and unblocked case. Both new cases fail with the old guard. The alias signature e2e test no longer waits for the move before its second pick.

## Prior art

- [2026-11-18-pr11191-keep-an-outlook-from-choice-made-while-the-draft.md](2026-11-18-pr11191-keep-an-outlook-from-choice-made-while-the-draft.md): a From choice made while the draft's provider write was in flight was lost; keep a pick made during pending work instead of dropping it.
- [2026-10-29-pr8792-keep-draft-identity-after-a-from-switch-or-reload.md](2026-10-29-pr8792-keep-draft-identity-after-a-from-switch-or-reload.md): after a move, act on the destination draft's identity; the same-inbox pick here saves to that draft.
- [2026-10-30-pr8804-keep-edits-through-lag-offline-and-cold-starts.md](2026-10-30-pr8804-keep-edits-through-lag-offline-and-cold-starts.md): sender changes under lag were lost or controls stayed wrongly disabled; keep From usable with feedback.
- [2026-12-04-pr13798-show-an-inbox-as-removing-until-its-disconnect-finishes.md](2026-12-04-pr13798-show-an-inbox-as-removing-until-its-disconnect-finishes.md): a control stayed live while its action was refused; disable or explain it in the same state.
