---
pr: 778
title: "fix(crm): name your own row in pipeline people pickers"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/pipeline-mention-picker.tsx"
  - "apps/web/tests/functional/pipeline-assignee-picker.spec.ts"
  - "apps/web/tests/functional/pipeline-assignee-picker/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr778-name-your-own-row-in-pipeline-people-pickers.md"
severity: user-facing
source: written
---

# fix(crm): name your own row in pipeline people pickers

[#778](https://github.com/macro-inc/macro-internal/pull/778).

## Symptom

In a pipeline Owner picker, the signed-in user's own row, listed first since
#719, showed only their address, while teammates saw the same person by name.

## Root cause

#719 built the added row from `useUserInfo().name`, the legacy identity
display name, which is empty for many accounts. The name people set in
Account settings comes from `useOwnUserName` (`/user/name`), which the
sidebar's "Signed in as" label already reads. The #719 fixture seeded a
legacy name, so its tests never saw the empty case.

## Fix

The people branch of `PipelineMentionPicker` names the row from
`useOwnUserName` with the sidebar's rule: the real first and last name parts
(not empty, not `N/A`), else the address. Only people cells mount that query.

## How it was found

The dev walk of #719, on a dev account.

## Prevention

The pipeline picker fixture now leaves the identity name empty and the spec
serves `/user/name`, as on dev. The desktop and phone cases and a
partly-set-name case (`N/A` first name) fail on the previous picker.

## Prior art

- #719 (`2026-12-10-pr719-list-the-signed-in-user-first-in-pipeline-people-pickers.md`):
  added the row; its name source was not checked.
- #12466 (`2026-11-30-pr12466-keep-the-account-name-in-settings-after-an.md`):
  `useOwnUserName` keeps its data through a failed refetch; a cold or offline
  load can still leave it empty, hence the address fallback.
- #13047 (`2026-12-02-pr13047-offer-yourself-when-your-name-is-typed-after-from.md`):
  self rows in name-matching menus are special-cased; with a name, typing it
  now finds your row, and `includeCurrentUser` keeps the directory's row
  without a duplicate.
