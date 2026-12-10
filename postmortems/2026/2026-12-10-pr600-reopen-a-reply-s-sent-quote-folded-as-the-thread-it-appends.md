---
pr: 600
title: "fix(email-compose): reopen a reply's sent quote folded, as the thread it appends"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/draft-editor-html.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/core/draft-editor-html.test.ts"
  - "apps/web/src/features/email-compose/primitives/undo-reopen.test.ts"
  - "apps/web/tests/email-e2e/states-send1-phone.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): reopen a reply's sent quote folded, as the thread it appends

[#600](https://github.com/macro-inc/macro-internal/pull/600).

## Symptom

On a phone, a reply opened again from the thread's Draft row while Undo was taking its schedule back showed the message it answers unfolded under the note, as if the user had written it. On dev, once that box saved, the draft held the quote as a plain blockquote, and the next send quoted the message a second time.

## Root cause

A saved reply's quote is a `div.macro_quote` carrying `data-classed-block`, the mark the editor imports as the appended thread (`getAppendedReplyElement(..., reopenable)`, macro-inc/macro#8798). The body built to send leaves the mark out, and that body is what a scheduled reply (and one whose send was undone) is stored with.

`draftEditorHtml` seeded a box with that body whole. The editor read the unmarked quote as the note's own text: shown unfolded, and saved without `.macro_quote`. On the next load `draftContainsAppendedReply` found no `div.macro_quote`, so `replyAppended` was false and the send appended the thread again.

The reopen is not new: the pre-#550 tree behaves the same (Email end-to-end browser runs 48505782555 before #550 and 48505787189 on main, both showing the reopened box with its quote unfolded). On CI the restored draft always replaced the reopened box's content afterwards, so the second copy needed the box to save first, which dev's slower service allowed.

## Fix

`draftEditorHtml` marks a quote built to send (`div.macro_quote` without `data-classed-block`, not inside another quote) before the editor imports it, so the box reopens it as the appended thread and saves it marked. Such a reply opens with the quote folded, as the composer showed it before sending. Saved drafts keep their mark through the server (`sanitize_authored_html` keeps `data-*`), so they are unchanged. A quote nested in the quoted message is left alone: a message sent from Macro carries its own `.macro_quote`, unmarked once its provider copy drops `data-*`, and the first version of this fix marked and folded it too (found in review).

## How it was found

The dev walk of #550: a phone reply scheduled, Undo pressed with the cancel held, and the Draft row tapped meanwhile. The saved draft afterwards held the quote as a plain blockquote.

## Prevention

- `draft-editor-html.test.ts`: the quote of a body built to send is marked when it seeds the composer; a Macro quote inside a quoted message is not.
- `undo-reopen.test.ts`: a reply reopened on the body built to send opens folded, saves its quote marked, and sends one copy. It fails without the fix (`expected 2 to be 1` with only the mark reverted). A saved reply quoting a message sent from Macro reopens unfolded.
- `states-send1-phone.spec.ts`: a reply reopened while Undo takes its schedule back keeps its quote folded, before and after the restore. It fails on main 3 of 3 (Email end-to-end browser run 48508866917); with the fix the phone spec passes 12 of 12 (run 48508871261).

## Prior art

- macro-inc/macro#8798 (no postmortem): added the `data-classed-block` mark so a reopened draft does not append its thread twice. Only saved drafts pass `reopenable`; a body built to send was never covered.
- macro-inc/macro#10150 (`2026-11-09-pr10150-don-t-send-another-client-s-quote-twice-from-a.md`): another client's quote seeded into the editor was sent twice; `draftEditorHtml` seeds such drafts with the replyless body. It recognizes provider markup only, not Macro's own unmarked quote.
- macro-inc/macro#601 (`2025-12-15-pr601-email-sending-emails-with-appended-replies.md`): `.macro_quote` became the single check that a body already carries its thread. Anything that loses the class on a round trip sends the thread twice.
