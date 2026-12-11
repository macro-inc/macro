---
pr: 897
title: "fix(crm): Rewrite refuses a bare first name, and Cancel drops the rules draft"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/core/email-rule-rewrite.ts"
  - "apps/web/src/features/crm/core/email-rule-rewrite.test.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.test.ts"
  - "apps/web/src/features/crm/views/email-policy-pages.tsx"
  - "apps/web/src/features/crm/views/email-policy-pages.test.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): Rewrite refuses a bare first name, and Cancel drops the rules draft

[#897](https://github.com/macro-inc/macro-internal/pull/897).

## Symptom

In the email sharing rules editor, asking Rewrite to share mail with a person by first name added the one contact whose whole name was that word. Several other people on the team shared the name, and the editor shows the pick only as a record id. Separately, Cancel left an unsaved or rewritten draft in place, and reopening the editor showed it with Save enabled, as if it were the saved rules.

## Root cause

`pickRecord` narrowed several name matches to the record whose name equals the value exactly. A one-word value that is also someone's whole name therefore always won. Cancel only navigated back. `beginEdit` returns early while an edit is open, which is how the draft survives the Preview round trip, and that same early return kept it after Cancel.

## Fix

For people and companies, a tie is broken by exact name only when the value is a full name of two or more space-separated words; a single word stays ambiguous and asks for an address. Threads keep the exact-subject tie-break. Cancel and the back link now call `discardEdit()`, which ends an unsaved edit. It keeps a saved edit and the preview run's draft, unlocks the editor at once, and uses an edit counter so a rewrite from the discarded edit neither lands nor unlocks a newer one.

## How it was found

A dev walk of the editor's Rewrite against the real model, as a test account, using natural requests ("share mail with Alice") and the keyboard.

## Prevention

Unit tests for one-word names (people, companies, hyphenated names), the thread exception, and discarding (a saved edit kept, a preview run kept current, the editor unlocked, a late rewrite dropped). Editor tests check that Cancel and Back discard and that Preview counts and Rule format keep the draft. Each test fails without its fix.

## Prior art

- [#474](https://github.com/macro-inc/macro-internal/pull/474) (match recipient address local part): recipient resolution keeps explicit ambiguity results instead of auto-picking a term that matches several people.
- #8765 (make agents ask which inbox's copy): when a choice is ambiguous and the person didn't make it, refuse and ask; never pick silently.
- #11942 (people ranking: relationship before exact name match): an exact name match alone is a weak signal for which person was meant.
- #506 (email compose reopens an undone send as it was left): the intentional opposite, where a draft survives; decide per exit path whether a draft is kept, rather than one early return covering every path.
