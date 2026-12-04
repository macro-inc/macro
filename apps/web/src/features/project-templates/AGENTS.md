# Project templates

Initiative template selection, isolated authoring sessions, and ordered
starter-task blueprints. Projects are initiatives, never Drive folders.

## Start here

- `context/project-templates.ts`: capabilities production composition supplies.
- `core/template.ts`: editor models, fill-blank application, and reordering.
- `queries/templates.ts`: scoped reads, capture, and revision-guarded saves;
  `queries/application.ts`: cleared fields and stable application identities.
- `views/project-template-controls.tsx`: picker and editor dialogs.
- `../projects/views/create-project.tsx`: the form shared by creation and
  template authoring.

## Boundaries

- Reuse `../templates/` for picker, identity, contents, and date rules. Keep
  service calls in query adapters and permission policy in the backend.
- Gate every entry point and query with `enable-project-templates`.
- Load the full writable property catalog only from a picker, editor, or
  capture; collection and identity mounts never trigger it.

## Gotchas

- Open the picker before fetching its first page; fetch further 100-item pages
  near the end or via Show more, keeping the backend `after` cursor. Search
  covers loaded pages only.
- Check a selected template missing from loaded pages by ID before detaching
  it: an incomplete page set never proves deletion.
- Remove deleted entries optimistically, keep pagination data, and restore the
  entry on failure.
- Preserve the parent project draft when entering or cancelling editing.
- Failed submissions keep the creation identity, the exact first request,
  date-rule state, and launch presets; recovery retries the admitted input
  even after rollout or template removal.
- Preserve hidden starter blueprints and inline fallbacks on save; their editor
  (`views/starter-tasks-editor.tsx`) stays unmounted until redesigned.
- Starter dates resolve from project start, or the apply day without one. Cap
  starter tasks at 100 and keep blueprint identities stable while reordering.
- Templates store no tags: applying one clears the draft's tags, the editor
  has no Tags pill, and tags picked afterwards ride the apply request.
- New-template visibility comes from the footer ownership switch; existing
  ownership is locked and the created project keeps its sharing choice.

## Checks

From `apps/web`:

- `bun run test src/features/projects src/features/task-composer src/features/task-templates src/features/block-md/util/taskComposerStorage.test.ts`
- `CACHE_QUERY_REVIEW=1 bun run test src/lib/graphql-cache/solid/create-live-query.test.ts src/features/projects/queries/create-project.test.ts`
  (cache call-site cost)
