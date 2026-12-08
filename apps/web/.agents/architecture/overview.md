# Frontend architecture

Read before creating a feature, a module, or a folder in the web app, or when restructuring one: where code goes, which layer may import which, and how modules and types are shaped.

## Feature layers (FE-33)

New and restructured features use the layered layout under `src/features/<feature>/`: `core/`, `queries/`, `primitives/`, `components/`, `views/`, and `context/`.
Read [feature layers](feature-layers.md) for what each layer may import, contracts, and the review checklist.

## Placement

- **DO** put feature code in `src/features/<feature>/`, in the layers above.
- **DO** put reusable composites with no feature owner in `src/components/<kebab-name>/` (`view-shell/`, `list/`, `date-selector/`); primitives go in `src/components/ui/`.
- **DO** put feature-free infrastructure in `src/lib/` (`queries/`, `service-clients/`, `graphql-cache/`, `tauri/`, `persistence/`, `core/util/`).
- **DON'T** move feature logic into `src/lib/core/util` or another generic module; keep generic code free of feature specifics and styling out of business logic (FE-16).
- **DON'T** create a directory for one file; put it beside its only consumer or in an existing sibling folder (FE-73).
- **DO** keep one component's local UI state in that component; a primitive owns real logic or is shared (FE-71).

## Imports (FE-18)

- **DO** import siblings by relative path inside a folder that has an `index.ts` barrel.
- **DON'T** import a package's own barrel from inside it; the barrel is for outside consumers.

```ts
// outside view-shell: use the barrel
import { setSidebarSectionCollapsed } from '@app/components/view-shell';
// inside block-md: relative path
import { MarkdownDocument, MarkdownDocumentContent } from './MarkdownDocument';
```

## Code shape

- **DO** write a multi-clause predicate as early returns, one reason per line.
- **DON'T** chain the same checks into one boolean expression.

```ts
// ✅
if (!previous) return false;
if (current.sender_id !== previous.sender_id) return false;
if (isDeleted(current) || isDeleted(previous)) return false;
if (hasThreadReplies(previous)) return false;
// ❌
return !!previous && current.sender_id === previous.sender_id &&
  !isDeleted(current) && !isDeleted(previous) && !hasThreadReplies(previous) && …;
```

- **DO** inline a trivial helper that has one call site; add a helper when its second real consumer exists.
- **DON'T** add a helper only to save lines.
- **DO** search for a shared helper or `@ui/components` wrapper before writing one; a re-implementation brings back fixed bugs (FE-17).
- **DON'T** nest ternaries; use early returns or named variables.

## TypeScript

- **DON'T** use `any`; use a real type, or `unknown` with a type guard (FE-21).
- **DO** trust `match(x)` to narrow each arm; don't add `Extract<>` aliases for it (FE-19).
- **DO** branch exhaustively with `match(…).exhaustive()`, not a hand-written `switch` (FE-20).
- **DON'T** cast to `ItemType`, a service `EntityType`, or `EntityReference['entity_type']` (FE-31).
- **DO** parse with `stringToItemType` from `@service-storage/itemType` (it maps `email`, `thread`, and `email_thread` to `email`) or `parseEntityType` from the `property` feature's `utils/entityConversion`; each service has its own `EntityType`.
- **DO** use `import type`, never an inline `import('module').Type`, and declare types at module scope.
- **DO** name module-level value constants in `SCREAMING_SNAKE_CASE` (schema definitions excepted) and functions and locals in `camelCase`.
- **DO** pass independently enabled UI features as a typed array prop, not parallel booleans.

```tsx
export function RowActionButtons(props: {
  actions: readonly InboxRowAction[]; // ✅ not showApprove/showDeny/… booleans
  pending: InboxDecision | undefined;
  onChoose: (action: InboxRowAction) => void;
}) {
```
