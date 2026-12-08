# Architecture

Where code goes, how modules and components are shaped, TypeScript, Tauri IPC, and
the standard libraries. Details for
[`architecture.md`](../../../.agents/rules/web/architecture.md) and
[`libraries.md`](../../../.agents/rules/web/libraries.md); reactivity is in
[solid](solid.md), queries in [data](data.md).

## Feature layers (FE-33)

[Frontend feature architecture](../../../docs/architecture/frontend-features.md) is
the source; read the section for the layer you touch instead of guessing:

- Directory shape and allowed imports:
  [layout and dependencies](../../../docs/architecture/frontend-features.md#layout-and-dependencies),
  [layer responsibilities](../../../docs/architecture/frontend-features.md#layer-responsibilities),
  [platform views](../../../docs/architecture/frontend-features.md#platform-views).
- Contracts and wiring: [feature-owned contracts](../../../docs/architecture/frontend-features.md#feature-owned-contracts),
  [separate production composition](../../../docs/architecture/frontend-features.md#separate-production-composition),
  [context, props, and host actions](../../../docs/architecture/frontend-features.md#context-props-and-host-actions).
- Tests, adoption, lint coverage: [testing the boundaries](../../../docs/architecture/frontend-features.md#testing-the-boundaries),
  [adopting the structure](../../../docs/architecture/frontend-features.md#adopting-the-structure),
  [enforcement and reference limitations](../../../docs/architecture/frontend-features.md#enforcement-and-reference-limitations).
- Before review, walk its [review checklist](../../../docs/architecture/frontend-features.md#review-checklist).
- The `ts-/tsx-feature-*` ast-grep rules check only paths in their `files` lists;
  production composition and contract inversion still need review.

## Placement

- Feature code: `src/features/<feature>/` in FE-33 layers.
- Reusable composites with no feature owner: `src/components/<kebab-name>/`
  (`view-shell/`, `list/`, `date-selector/`, `discussion/`). Primitives:
  `src/components/ui/` ([ui components](ui-components.md)).
- Feature-free infrastructure: `src/lib/` (`queries/`, `service-clients/`,
  `graphql-cache/`, `tauri/`, `persistence/`, `core/util/`). FE-16: feature logic
  never moves into `src/lib/core/util`.
- FE-73: one file goes beside its only consumer, not into a new folder.
- FE-71: a primitive owns real logic or is shared; `menuOpen`/`drawerOpen` in
  `NotificationRowMenu` stay local signals.

## Imports (FE-18)

- Inside a folder with an `index.ts` barrel, import siblings by relative path; the
  barrel is for outside consumers.

```ts
// ✅ src/features/email-view/email-view-context.tsx (outside view-shell)
import { setSidebarSectionCollapsed } from '@app/components/view-shell';
// ✅ src/features/block-md/component/Block.tsx (inside block-md)
import { MarkdownDocument, MarkdownDocumentContent } from './MarkdownDocument';
```

## Compound components

- One context per compound component, provided by `Root`; parts read it through a
  hook that throws outside `Root`. Export parts on `Object.assign(Root, { … })`.
  Model on `src/components/view-shell/ViewBreadcrumbs.tsx`:

```tsx
const ViewBreadcrumbsContext = createContext<ViewBreadcrumbsContextValue>();

function useViewBreadcrumbsContext() {
  const context = useContext(ViewBreadcrumbsContext);
  if (!context) {
    throw new Error('ViewBreadcrumbs items must be inside <ViewBreadcrumbs.Root>');
  }
  return context;
}
// …
export const ViewBreadcrumbs = Object.assign(Root, {
  Root, Button: BreadcrumbButton, ReturnButton, Item, Separator, Outlet,
});
```

- Usage: `src/features/email-view/email-view.tsx` (`Root`) and
  `components/EmailHeader.tsx` (`Item`, `Button`, `Outlet`). More: [ui components](ui-components.md).

## Provider and parts

- A surface shared by a block and a view is a provider plus parts, not a host
  component with many slot props. Each host composes its own chrome around the
  parts.
- Reference: `MarkdownDocument` (`src/features/block-md/component/MarkdownDocument.tsx`)
  builds a `MarkdownDocumentContextValue` of accessors (state from
  `createMarkdownDocumentState()` unless the host passes `state`) and provides it;
  `MarkdownDocumentContent` is a part. Both `block-md/component/Block.tsx` and
  `drive-view/views/MarkdownDetail.tsx` host it. From `MarkdownDetail.tsx`:

```tsx
<MarkdownDocument documentId={props.documentId} kind={props.kind} state={state} /* … */>
  <HostedMarkdownHeader /* … */ onDuplicate={props.onDuplicate} onDelete={props.onDelete} />
  <SidePanel.Layout headerToggle={false} floating>
    {/* … */}
    <MarkdownDocumentContent hotkeyScope={panel.splitHotkeyScope} /* … */ />
  </SidePanel.Layout>
</MarkdownDocument>
```

## Legacy blocks (FE-34, FE-47)

- Descendants get identity, permissions, state, and owners from a feature context
  or props. Shared code that needs a host capability gets it from the owning
  surface's context, never `BlockContext`.
- The adapter reads block state once and passes plain values. From
  `src/features/block-video/video-block.tsx`:

```tsx
const documentId = useBlockId();
const canComment = useCanComment();
const isOwner = useIsDocumentOwner();
// …
<MacroVideoReview documentId={documentId} videoUrl={blockData()?.videoUrl}
  canComment={canComment()} canModerate={isOwner()} />
```

- Block editors and composers: [composer, editor, block](walkthroughs/composer-editor-block.md).

## Code shape

- [CODING.md](../../../CODING.md) applies: break up compound conditions, no
  helpers just to save lines. A multi-clause predicate is early returns, one
  reason per line. From `src/features/channel/Channel/message-grouping-meta.ts`:

```ts
// ✅
if (!previous) return false;
if (current.sender_id !== previous.sender_id) return false;
if (isDeleted(current) || isDeleted(previous)) return false;
if (hasThreadReplies(previous)) return false;
// ❌ the same checks, chained (rewritten for contrast)
return !!previous && current.sender_id === previous.sender_id &&
  !isDeleted(current) && !isDeleted(previous) && !hasThreadReplies(previous) && …;
```

- Inline a trivial helper with one call site; add a helper when its real second
  consumer exists, not before.
- FE-17: search for the shared helper or Kobalte wrapper before writing one.

## TypeScript

- FE-19/20: `match(x)` narrows each arm; don't add `Extract<>` aliases for it.
- FE-31: parse with `stringToItemType` (`@service-storage/itemType`, maps `email`,
  `thread`, `email_thread` to `email`) or `parseEntityType`
  (`src/features/property/utils/entityConversion.ts`); each service has its own
  `EntityType`.
- Independently enabled UI features are a typed array prop. From
  `src/features/notifications-inbox/components/row-action-buttons.tsx`:

```tsx
export function RowActionButtons(props: {
  actions: readonly InboxRowAction[]; // ✅ not showApprove/showDeny/… booleans
  pending: InboxDecision | undefined;
  onChoose: (action: InboxRowAction) => void;
}) {
```

## Tauri IPC (FE-56)

- Covers `invoke`, `listen`, `addPluginListener`, `unregister`, and plugin
  wrappers: native resources are often gone at teardown, so the call rejects.
- `UnlistenFn` is typed `() => void` but returns the IPC promise. For a listener
  still pending at cleanup, await it in a named helper. From
  `src/components/app/tab-layout/close-tab-shortcut.ts`:

```ts
const unlisten = window.listen(CLOSE_TAB_EVENT, () => { /* … */ });
onCleanup(() => fireAndForget(stopListening(unlisten), SURFACE));

async function stopListening(unlisten: Promise<UnlistenFn>): Promise<void> {
  const stop = await unlisten;
  fireAndForget(stop(), SURFACE);
}
```

- A channel `onmessage` handler catches its own errors; one throw stalls every
  later message. The ast-grep rule also catches IPC chains returned from an
  `onCleanup` arrow; plain unlisten calls still need review.
- WKWebView and platform behavior: [native](native.md).

## Libraries

Applies to `apps/web` and `packages/` except `packages/sdk` and `services/`.

- **FE-35** `.otherwise` is for open domains (arbitrary strings, error codes).
  A payload whose sender ships separately (Tauri plugin, worker, network) but
  has a closed type keeps the compile-time check with
  `.exhaustive((unknown) => fallback)`; bare `.exhaustive()` only for
  client-built values. From `src/features/billing-lab/queries/fixture-team.ts`:

```ts
return match(role) // TeamRole: generated service enum
  .with(TeamRole.owner, () => 'owner' as const)
  .with(TeamRole.admin, () => 'admin' as const)
  .with(TeamRole.member, () => 'member' as const)
  .exhaustive(() => undefined); // ✅ read path falls back
```

  Write paths and request handlers fail instead (`err`, a rejected mutation, an
  `ok: false` reply); never send a default.
- **FE-36** After `if (r.isErr()) return …`, read `r.value`. Enter throwing code
  with `ResultAsync.fromPromise`, `Result.fromThrowable`, or `catchToResult`
  (legacy `ResultError`). From
  `src/features/whatsapp-linked/queries/authenticator.ts`:

```ts
return ResultAsync.fromPromise(
  invoke<Record<string, unknown>>('whatsapp_passkey_authenticate', { /* … */ }),
  passkeyFailure // → { kind: 'passkey-failed', message }
);
```

- **FE-37** `queryFn: ({ signal }) => throwOnErr(() => listTaskTemplates(teamId, signal))`
  (`src/features/task-templates/queries/templates.ts`). FE-38 and everything else
  about queries: [data](data.md).
- **FE-39** Debounce a reactive input with `debouncedDependent`. From
  `src/features/crm/crm-search.ts`:

```ts
const query = debouncedDependent(() => search().trim(), COMPANY_PICKER_SEARCH_DEBOUNCE_MS);
const settling = () => search().trim() !== query();
```

- **FE-79** `@macro-inc/machine` how-to: [solid › state machines](solid.md#state-machines).
- **FE-40** Classes: `cn(…)` from `@ui/utils/classname`.
- **FE-41** `safeFetch` (`@core/util/safeFetch`), `fetchWithToken`
  (`@core/util/fetchWithToken`), `fetchWithAuth` (`src/lib/service-clients/service-auth/fetch.ts`).
- **FE-45** `makePersistedState` lives in `src/lib/persistence` (see
  `email-view-context.tsx`). `@tanstack/solid-virtual` still backs some existing
  lists (channel thread list, channel rail, database table, kanban); new lists use
  `virtua`.
- **FE-46** `deepEqual` is in `@core/util/compareUtils`; `@tanstack/pacer` gives
  `AsyncBatcher` and `Queuer` for request coalescing. `effect` lives in
  `lib/graphql-cache/worker/**` and the Soup/contacts backfill and sync stream
  modules, never beside neverthrow.
- **FE-76** The root `typescript` export has no compiler API. `typescript/async` is
  for Bun (the sync API can't use Bun's pipes). Import `typescript6`
  (`npm:typescript@6.0.3`) only for synchronous callers under Bun or checker-heavy
  generators, and patch dependencies that need the classic API to it
  (`@hey-api/openapi-ts`, Pulumi's ts-node in `infra/`). Installing
  `@typescript/typescript6` would make every `tsc` script run TypeScript 6 (Bun
  links the alphabetically first `tsc` bin). The agent runtime's
  `typescript@5.9.3` ships in its image; changing it is a teammate major.
