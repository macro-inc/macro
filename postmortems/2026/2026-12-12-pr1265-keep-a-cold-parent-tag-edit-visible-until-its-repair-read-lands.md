---
pr: 1265
title: "fix(web): keep a cold-parent tag edit visible until its repair read lands"
date: 2026-12-12
area: "web"
crates:
  - "apps/web"
paths:
  - "apps/web/src/lib/queries/properties/graphql/entity-options.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity-options.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.ts"
  - "postmortems/2026/2026-12-12-pr1265-keep-a-cold-parent-tag-edit-visible-until-its-repair-read-lands.md"
severity: user-facing
source: written
---

# fix(web): keep a cold-parent tag edit visible until its repair read lands

[#1265](https://github.com/macro-inc/macro-internal/pull/1265)

## Symptom

A first tag added to an entity whose cached parent relation was incomplete
showed at once, then vanished from the detail, list and grouped views while
the save settled, and came back when a refetch landed. The functional test
`optimistic-mutations.spec.ts` "incomplete property relation at enqueue
(first=true)" failed on every Main Tests run.

## Root cause

A cold or incomplete parent gets no link recipe, so the targeted
`EntityProperties` read is the only way readers see the commit. #11844
(d9505ebbbb) changed that read from `onlyOnLinkFailure: true` to "true only
when links exist". With the flag unset, the exchange ran it as a background
membership refresh. The mutation settled and the TanStack in-flight overlay
cleared before the read published.

## Fix

Always mark the parent read as a link repair in the tag-picker
(`entity-options.ts`) and single-property (`entity.ts`) paths. The engine
still keeps a repair when there are no recipes, and settlement now waits for
it and for the readers it changes.

## How it was found

Reproduced locally with the functional runner. Logging the visible and
in-flight option ids in `useDocTags`, and the revalidation in
`revalidateAfterSettlement`, showed the read arriving with
`onlyOnLinkFailure` unset and `affectedOps: []`, so nothing waited for it.
The failure goes back past the first Main Tests runs on this repo, earlier
than the range first suspected.

## Prevention

The functional case already covers this. The unit case for a cold-parent save
now expects the repair flag instead of the regressed value.

## Prior art

#9771 (`2026-11-05-pr9771-stop-a-dropped-link-repair-stalling-the-mutation.md`):
link repairs are awaited before settlement, so a repair that never runs or
publishes shows up as a stall or a flicker. Here the read had stopped being a
repair at all.
