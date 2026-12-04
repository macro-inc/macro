# Project templates

## Scope

Initiative template selection, isolated authoring sessions, and ordered starter-task blueprints. Projects are initiatives, never Drive folders.

## Start here

- `context/project-templates.ts`: source and mutation capabilities supplied by production composition.
- `core/template.ts`: editor models, fill-blank application, and stable blueprint reordering.
- `queries/templates.ts`: account/team-scoped production reads, lossless configuration conversion, capture, and revision-guarded saves.
- `queries/application.ts`: explicit cleared fields and stable application identities; tags drafted on a templated project are added to the apply request as `multi_select_option` values (templates themselves store no tags, so applying one clears the draft's tags).
- `views/project-template-controls.tsx`: shared picker composition and independent editor dialogs.
- `views/starter-tasks-editor.tsx`: retained, unmounted starter editor; no web entry point exposes starter-task editing.
- `../projects/views/create-project.tsx`: the project form shared by creation and template authoring.

## Boundaries

- Reuse `../templates/` for picker, identity, contents, and fixed/relative date rules.
- Keep service calls in query adapters and permission policy in the backend.
- Gate every entry point and query with `enable-project-templates`.
- Load the complete writable property catalog only from a template picker, editor, or capture action; project collection and identity mounts must not trigger it.
- Set new-template visibility with the footer ownership switch, lock existing ownership, and preserve the created project's sharing choice.
- Open the picker before fetching its first page; fetch subsequent 100-item pages near the scroll end or through Show more, retaining the backend `after` cursor. Search covers loaded pages only.
- Gate pending template page reads before projecting data; disable loaded choices until definitions are ready while the trigger and parent composer remain mounted.
- Preserve the parent project draft when entering or cancelling template editing.
- Use the shared dirty-dismissal guard and shared header Delete action; keep Cancel/Save together in the footer without wrapping.
- Check a selected template missing from loaded pages by ID before detaching it; never treat an incomplete page set as proof of deletion.
- Remove deleted entries optimistically from viewer-scoped pages, retain pagination data, and restore the removed entry on failure.
- Retain the creation identity on failed project submissions and retries.
- Preserve the exact first request, date-rule state, and launch presets in failed drafts; lock recovery fields and retry the admitted input even after rollout or template removal.
- Preserve hidden starter blueprints and inline fallbacks on save; keep their frontend editor, list, and section unmounted until redesigned.
- Resolve both starter date offsets from project start, or apply day when project start is absent.
- Cap starter tasks at 100 and keep blueprint identities stable while reordering.

## Checks

- From `apps/web`: `bun run test src/features/projects src/features/task-composer src/features/task-templates src/features/block-md/util/taskComposerStorage.test.ts`.
- From `apps/web`: `bun run type-check`.
- From root: `just check`.
- Browser checks belong to the user.
- Measure cache call sites with `CACHE_QUERY_REVIEW=1 bun run test src/lib/graphql-cache/solid/create-live-query.test.ts src/features/projects/queries/create-project.test.ts`.
