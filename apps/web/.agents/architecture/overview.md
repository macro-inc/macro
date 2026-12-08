# Frontend architecture

Read before creating a feature, a module, or a folder in the web app, or when restructuring one: where code goes, which layer may import which, and how modules and types are shaped.

## Feature layers (FE-33)

New features and restructured features use this layout under `src/features/<feature>/`.
Create only the directories that own something.

```text
src/features/<feature>/
  core/           feature vocabulary and pure transformations
  queries/        wire decoding, query and mutation factories, cache orchestration
  primitives/     reactive state and actions, no JSX
  components/     presentational JSX driven by props
  views/          use-case composition of context, primitives, and components
  context/        feature contracts and the provider/consumer
  tests/          test clients, context builders, and wire helpers shared by tests
  <feature>.tsx   app-facing production entry point; mounts the provider
```

Tests live beside the module they exercise as `*.test.ts`; `tests/` holds only shared helpers.
Name modules in kebab-case; components stay PascalCase and reactive factories start with `create…`.
No root `index.ts` or per-directory barrel is required.

### What each layer may import

| Layer | Owns | May import | Never imports |
| --- | --- | --- | --- |
| `core/` | Domain types, unions, grouping, descriptions | Pure libraries (`date-fns`, `ts-pattern`) | Solid, JSX, query clients, generated GraphQL types, app contexts, other layers |
| `queries/` | Query factories, variables, pagination, decoders, mutation and cache work | `core/`, shared query infrastructure, generated documents | Rendering code |
| `primitives/` | View-state unions and named actions for a use case | `core/`, contract types | Concrete query adapters, components, views |
| `components/` | Rendering supplied values and callbacks | `core/`, display types from `context/` | Queries, primitives, the feature context at runtime, navigation |
| `views/` | Wiring context, primitives, and components for one use case | Every layer above | |
| `context/` | Capability contracts and the provider/consumer | `core/` | Production modules, fallbacks |

- **DON'T** create an import cycle between layers, including through barrels or aliases.
- **DO** decode transport data in `queries/` and return feature models; keep generated fragments out of rendering.
- **DO** name a typed projection `toX` (`toEmailThread`); reserve `decode`/`parse` for real decoding or validation.
- **DO** keep a missing entity distinct from a found entity with no data.

### Contracts and production composition

- **DO** let the consumer own the interface: a primitive takes a narrow feature source (accessors for data, status, and actions), and a `queries/` adapter implements it.
- **DON'T** hand a primitive a raw GraphQL client, a generated response type, or a library-specific query result.
- **DON'T** wrap a helper in an interface when there is no independent behavior to protect; a resolver function is already a contract.
- **DO** assemble real adapters in the app-facing entry point (`<feature>.tsx`) and pass them through the provider.
- **DON'T** import production services from `context/`, or fall back to them with `useContext(Context) ?? appContext()`; the import alone pulls them in.
- **DO** make the context hook throw when the provider is missing.
- **DO** gate a feature flag at the mounting boundary, before any query is created.

```tsx
// context/activity-context.tsx
const Context = createContext<ActivityContext>();
export const ActivityProvider = Context.Provider;
export function useActivityContext(): ActivityContext {
  const context = useContext(Context);
  if (!context) throw new Error('ActivityProvider is required');
  return context;
}

// activity.tsx: production entry point
export function Activity() {
  const context = createAppActivityContext();
  return (
    <ActivityProvider value={context}>
      <MyActivityView onOpen={openEntityInSplit} />
    </ActivityProvider>
  );
}

// views/my-activity-view.tsx
const context = useActivityContext();
const state = createMyActivityState(context.createFeed());
```

### Context, props, or callback

| Value | Goes in |
| --- | --- |
| Capability used the same way on every surface (a data source, the viewer, a name lookup) | Feature context contract |
| Data that identifies this instance (an entity ID) | Props, passed to factories as accessors |
| Derived screen state | A primitive |
| Resolved display for one leaf | Component props |
| Policy the embedding surface chooses (what "open" does) | A callback prop such as `onOpen(target)` |
| Rollout decision | The mounting wrapper or host |

- **DON'T** add one consumer's prepared result to the context when it can be derived from existing capabilities.
- **DO** name a feature context for what it is (`EmailComposeContext`, `useEmailComposeContext`), not `deps` or `environment`.

### Platform views

An app view that opens on both desktop and touch has two compositions in separate files.

```text
<entry>.tsx                    providers, shared state, the one device switch
views/<name>.tsx               desktop layout, chrome, actions
views/mobile/<name>.tsx        Mobile<Name>: touch layout, chrome, actions
views/shared/<name>-parts.tsx  parts both views render
```

- **DO** put the only device switch in the entry: `<Show when={isTouchDevice()} fallback={<X />}><MobileX /></Show>`.
- **DO** keep providers, queries, flow tracing, and restoration above the switch, so flipping it loses nothing.
- **DO** let a shared part adapt size, spacing, and input handling; each view decides which controls exist.
- **DON'T** make a shared part a set of actions; return actions by name and let each view list the ones it shows.
- **DON'T** import from `views/mobile/` anywhere but the entry.

### Enforcement

- **DO** add an adopting feature's layer globs to the `files` list of both the `ts-` and `tsx-` variants of every `feature-*` ast-grep rule.
- **DO** scan the feature with `bunx --yes @ast-grep/cli@0.44.1 scan apps/web/src/features/<feature>` from the repository root.
- **DON'T** treat a clean scan as a review: the rules are warnings, cover only registered paths, and do not check production composition or contract inversion.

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
