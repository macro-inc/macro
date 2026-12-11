---
pr: 993
title: "fix(crm): offer Delete in row menus only to the role the team's settings allow"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/team-config.ts"
  - "apps/web/src/features/crm/queries/record-deletion-permission.test.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr993-offer-delete-in-row-menus-only-to-the-allowed-role.md"
severity: user-facing
source: written
---

# fix(crm): offer Delete in row menus only to the role the team's settings allow

[#993](https://github.com/macro-inc/macro-internal/pull/993).

## Symptom

On a team whose CRM settings let only owners delete, an admin saw **Delete** in People row menus, the phone row sheet and the People selection toolbar. Pressing it ended in the refusal toast, and Delete stayed offered afterwards. The record page was right: Delete there was disabled with "Ask a team owner to delete this record." Companies rows looked right only when a Companies view had already loaded the team's CRM settings in the same session.

## Root cause

The app-wide row menus (`useCrmRecordDeletion`, mounted in every soup list through `createSoupEntityActions`) built their own query over the team's CRM settings with `enabled: false`, on purpose: those menus exist in every list, so they deliberately never fetched. Without cached settings, the decision fell back to the team role alone: admins and owners. The refusal path called `invalidateQueries` on the settings key, but invalidation only refetches queries that an enabled observer is watching, so the re-read never reached the menus. The record page reads the same settings through `useTeamCrmConfig` and `createCrmPermissions`, so the two surfaces decided from different sources.

## Fix

`createRecordDeletionPermission` (in `queries/team-config.ts`) decides Delete for the menus by the record page's rule (`roleSatisfies` against `delete_records_role`):

- It reads the settings only for an admin or owner who can use CRM (`useCanUseCrm`, with the flag on). A member may never delete, so a member sends no request.
- Nobody is offered Delete until the settings are read.
- A failed later read keeps the last answer.
- The menus now observe the query, so a refusal's invalidation refetches it and Delete turns off.
- The team and settings queries are read only behind `queryReadyGate`, so the lists that mount these menus never suspend on them.

## How it was found

Found in the dev walk of permanent deletion: as an admin on a team whose delete role is Owner, the People row menu offered Delete, while the company row menu and the record pages correctly did not.

## Prevention

`queries/record-deletion-permission.test.ts` drives the function with an injected settings reader, team and query client. It checks:

- the decision for each role and setting combination, and that nobody may delete before the read;
- that members and a still-loading team send no read;
- that the read waits for availability;
- that a refusal's re-read turns Delete off;
- that a failed later read keeps the answer.

With the old logic (settings query disabled, admin fallback) put back in the function, 6 of its 8 tests fail. The two that pass are the no-read cases.

## Prior art

- #907 fixed the same split for the Trash: the server enforced `delete_records_role` while the web Trash followed other rules, so admins saw Restore enabled. Its refusal re-read is the `invalidateQueries` call this fix makes effective for row menus. Lesson: read a permission from the source the server enforces, and make sure a "read it again" path has an observer that refetches.
- #809 introduced `delete_records_role`, enforced on the server only; the web surfaces have been catching up with it since.
- #476's postmortem records the reverse TanStack behavior: invalidating a query declared `enabled: false` does refetch it when an observer enables it. Whether a refetch happens depends on the observers, not on the invalidation.
