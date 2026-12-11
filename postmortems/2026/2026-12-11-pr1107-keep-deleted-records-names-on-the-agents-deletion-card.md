---
pr: 1107
title: "fix(crm): keep deleted records' names on the agent's deletion card"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-reviews/primitives/crm-deletion-review.test.ts"
  - "apps/web/src/features/agent-reviews/primitives/crm-deletion-review.ts"
  - "apps/web/src/features/agent-reviews/views/crm-deletion-review.tsx"
  - "apps/web/src/features/crm/core/mailbox-removal.test.ts"
  - "apps/web/src/features/crm/core/mailbox-removal.ts"
  - "apps/web/src/features/crm/crm-deletion-review.tsx"
  - "postmortems/2026/2026-12-11-pr1107-keep-deleted-records-names-on-the-agents-deletion-card.md"
severity: user-facing
source: written
---

# fix(crm): keep deleted records' names on the agent's deletion card

[#1107](https://github.com/macro-inc/macro-internal/pull/1107).

## Symptom

After pressing Delete in an agent's CRM deletion review card, each listed record's chip changed from the record's name to No Access.

## Root cause

The card lists records as live `ItemPreview` chips by id. Once the deletion went through, a deleted CRM record no longer resolves for anyone, so the preview fell to its No Access state; the card had no other source for the name.

## Fix

Once the card's item is completed, the review primitive exposes the deletion's Trash id, and the card reads that Trash entry (`createTrashRemoval`) and labels each chip with the name the Trash lists (`trashRecordNames`). It reads the query's data only after `isSuccess`, since reading solid-query's `data` while pending suspends the nearest boundary, which here is the whole card. A chip shows the loading chip while the read runs, and falls back to the live preview when the Trash has no name for it: before the deletion, after a restore or the 30-day purge, or for a person deleted with their own company, whom the Trash lists only as a count under the company.

## How it was found

Dev walk of the agent's deletion review card on a throwaway company.

## Prevention

`mailbox-removal.test.ts` pins how a removal's records are named, and `crm-deletion-review.test.ts` pins that the Trash id appears only once the records went. A label the app needs after an entity is deleted comes from data that outlives the entity, not from a live preview of it.

## Prior art

- [#13245](https://github.com/macro-inc/macro/pull/13245) (`postmortems/2026/2026-12-03-pr13245-show-channel-messages-in-timelines-instead-of-no.md`) and [#8818](https://github.com/macro-inc/macro/pull/8818) (`postmortems/2026/2026-10-26-pr8818-show-shared-pull-requests-instead-of-no-access.md`): a generic `ItemPreview` shows No Access whenever its lookup fails; give the chip data the caller already has, or a dedicated resolver.
- [#3949](https://github.com/macro-inc/macro/pull/3949) (`postmortems/2026/2026-06-10-pr3949-pasted-email-mentions-no-longer-show-as-deleted.md`): how the preview dataloader tells `no_access` from `does_not_exist`.
- Commit 3bc75f9d304 (#13571): the Delete confirmation names items from data in hand instead of waiting on live previews.
