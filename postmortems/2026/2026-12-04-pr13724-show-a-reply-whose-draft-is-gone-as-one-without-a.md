---
pr: 13724
title: "fix(suggestions): show a reply whose draft is gone as one without a draft"
date: 2026-12-04
area: "suggestions"
crates:
  - "email"
  - "suggestions"
  - "sdk"
  - "web"
paths:
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/suggestions/AGENTS.md"
  - "crates/suggestions/src/domain/model.rs"
  - "crates/suggestions/src/domain/ports.rs"
  - "crates/suggestions/src/domain/service.rs"
  - "crates/suggestions/src/outbound/email_drafts.rs"
  - "crates/suggestions/src/outbound/pg_suggestion_repo.rs"
  - "apps/web/src/features/suggestions/queries/decode.ts"
  - "packages/sdk/src/entities/suggestions/suggestion.ts"
severity: user-facing
source: written
---

# fix(suggestions): show a reply whose draft is gone as one without a draft

[#13724](https://github.com/macro-inc/macro/pull/13724), opened 2026-12-04.

## Symptom

After the person deleted a reply Macro had drafted, its For you card still
said "A reply is drafted" and offered Open draft, also after a reload.

## Root cause

A reply suggestion keeps its draft as a stored link (the thread, with the
draft as the part), and the feed returned that link as the card's draft
without checking it. Deleting a draft publishes no event, and the events
resolver only handles sends and whole-item deletes, so nothing ever told the
suggestion. The link can't simply be dropped either: a suggestions session
reads it, and a draft that no longer loads is how it knows the person deleted
it and shouldn't write another.

## Fix

The feed checks, in one read of the person's own inboxes, which returned
cards' drafts are still unsent drafts (the rule attaching one already uses)
and marks each `unsent`. The web decoder shows a draft marked `unsent: false`
as none, so the card reads like a reply suggestion without a draft; the SDK's
`draft` follows the same mark from `list()`. The stored link and `review()`
are unchanged.

## How it was found

The dev end-to-end check of a Macro-drafted reply, after deleting the draft as
cleanup.

## Prevention

Service and adapter tests: a deleted draft stays linked and the feed marks it
not unsent; the batched read counts only unsent drafts in the person's own
inboxes. Decoder and SDK tests show a draft marked gone as none, and keep it
when the server sends no mark.

## Prior art

- [#13433](https://github.com/macro-inc/macro/pull/13433) postmortems/2026/2026-12-03-pr13433-draft-only-in-owned-inboxes-link-drafts-to-for-you.md: linked drafts to For you under the own-inbox rule this check reuses.
- [#10988](https://github.com/macro-inc/macro/pull/10988) postmortems/2026/2026-11-17-pr10988-keep-a-reply-suggestion-open-until-the-person.md: a reply suggestion stays open until the person replies; its card state follows the person's mail, not the session's writes.
- Pattern: feed state no event covers is checked when the feed is read (the access filter, routine texts), not reconciled by a resolver.
