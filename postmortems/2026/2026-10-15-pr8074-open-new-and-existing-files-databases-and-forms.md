---
pr: 8074
title: "fix(drive): open new and existing files, databases and forms inline in Drive"
date: 2026-10-15
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/types.ts"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/context/drive-context.tsx"
  - "apps/web/src/features/drive-view/drive-create-menu.test.tsx"
  - "apps/web/src/features/drive-view/drive-create-menu.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/primitives/drive-detail-trail.test.ts"
  - "apps/web/src/features/drive-view/primitives/drive-detail-trail.ts"
  - "apps/web/src/features/drive-view/primitives/drive-route-schema.ts"
  - "apps/web/src/features/drive-view/primitives/drive-route.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/AGENT_GUIDE/databases.md"
  - "docs/AGENT_GUIDE/documents.md"
  - "docs/AGENT_GUIDE/forms.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(drive): open new and existing files, databases and forms inline in Drive

[#8074](https://github.com/macro-inc/macro/pull/8074), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Creating a spreadsheet from Drive's **New** menu blanked the whole Drive pane, sidebar included, then rebuilt it. Databases and forms left Drive entirely, both when created and when opened from the list. Now everything Drive creates or opens shows in place: files, databases and forms all behave the way opening an existing document does.

**Cause:** Drive's New menu used the launcher's generic flow. That flow swaps the pane for a `loading` component, then opens `{ type, id }`.
- Files went through a legacy redirect to `/drive/<type>/<id>`. Drive was unmounted and remounted, and creating inside a folder dropped you at the My Files root.
- Databases and forms had no Drive detail route at all, so they replaced Drive with `/database/<id>` and `/form/<id>`.

**Fix:**
- `runCreateAction` takes an optional `openCreated` (`OpenCreatedItem`) from the surface that asked to create something.
  - Every block creator skips the loading pane and passes it the new id.
  - If it declines, the item opens in a split as before.
- Drive passes its inline detail navigation (`navigation.openRoot`). The new item opens at `/drive[/folder/<id>]/<type>/<id>` with the sidebar and list state kept.
- Drive's detail routes now also accept `database` and `form` (`DRIVE_DETAIL_TYPES`).
  - The trail schema accepts their targets.
  - List rows and favorites open them inline.
  - They render through `PreviewPanel` with their own header, like spreadsheets.
- **Scope:** only Drive's routes take the new types.
  - `/app/database/<id>` and `/app/form/<id>` links still open standalone.
  - Home's `home-document` route keeps document-only params, so Home's block preview still handles databases and forms.

Files, before (left) and after (right), 4x slow motion:

[drive_new_spreadsheet_before_after.mp4](https://cursor.com/agents/bc-a0d51888-ad59-4949-864c-b5ffd5d54f67/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdrive_new_spreadsheet_before_after.mp4)

Databases and forms after this change, 2x slow motion:

[drive_new_database_and_form_inline.mp4](https://cursor.com/agents/bc-a0d51888-ad59-4949-864c-b5ffd5d54f67/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdrive_new_database_and_form_inline.mp4)

[Frames before and after](https://cursor.com/agents/bc-a0d51888-ad59-4949-864c-b5ffd5d54f67/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdrive_spreadsheet_create_frames.png)

**Testing** (local stack, headless Chrome):
- **Remount check:** a `MutationObserver` on Drive's New button showed the same node kept for spreadsheet, document, database and form creation, with no `/app/component/loading` step.
- **Database and form:**
  - Creating either opens it inline, at `/app/drive/database/<id>` and `/app/drive/form/<id>`.
  - Opening an existing one from the list does the same.
  - Back, the My Files breadcrumb, and reload all work.
  - The database grid renders, and renaming its title inside Drive works.
- **Other entry points:** a direct `/app/database/<id>` link still opens standalone.
- **Inside a

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/8074)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/Launcher.test.tsx`
- `apps/web/src/features/drive-view/drive-create-menu.test.tsx`
- `apps/web/src/features/drive-view/primitives/drive-detail-trail.test.ts`

## Prior art

_not recorded_
