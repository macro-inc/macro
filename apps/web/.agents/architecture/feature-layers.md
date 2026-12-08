# Feature layers

Read before creating a feature, restructuring one, or adding a module to a layered feature: the directory layout, what each layer may import, contracts and providers, and the review checklist.

## Layout

New features and restructured features use this layout under `src/features/<feature>/` (FE-33).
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

## What each layer may import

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

## Contracts and production composition

- **DO** let the consumer own the interface: a primitive takes a narrow feature source (accessors for data, status, and actions), and a `queries/` adapter implements it.
- **DON'T** hand a primitive a raw GraphQL client, a generated response type, or a library-specific query result.
- **DON'T** wrap a helper in an interface when there is no independent behavior to protect; a resolver function is already a contract.
- **DO** assemble real adapters in the app-facing entry point (`<feature>.tsx`) and pass them through the provider.
- **DON'T** import production services from `context/`, or fall back to them with `useContext(Context) ?? appContext()`; the import alone pulls them in.
- **DO** make the context hook throw when the provider is missing.
- **DO** gate a feature flag at the mounting boundary, before any query is created.

The target shape, with illustrative names:

```tsx
// context/notes-context.tsx: the contract, no production imports
const Context = createContext<NotesContext>();
export const NotesProvider = Context.Provider;
export function useNotesContext(): NotesContext {
  const context = useContext(Context);
  if (!context) throw new Error('NotesProvider is required');
  return context;
}

// notes.tsx: the app-facing entry point builds the real adapters
export function Notes() {
  const context = createAppNotesContext();
  return (
    <NotesProvider value={context}>
      <NotesView onOpen={openEntityInSplit} />
    </NotesProvider>
  );
}

// views/notes-view.tsx
const context = useNotesContext();
const state = createNotesState(context.createFeed());
```

## Context, props, or callback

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

## Enforcement

- **DO** add an adopting feature's layer globs to the `files` list of both the `ts-` and `tsx-` variants of every `feature-*` ast-grep rule.
- **DO** scan the feature with `bunx --yes @ast-grep/cli@0.44.1 scan apps/web/src/features/<feature>` from the repository root.
- **DON'T** treat a clean scan as a review: the rules are warnings, cover only registered paths, and do not check production composition or contract inversion.

## Platform views

Desktop and mobile compositions of a view follow the same layers: read [mobile](../mobile/overview.md).

## Restructure an existing feature

1. Map the existing use cases and consumers: routes, side panels, tool renderers, and tests.
2. Extract the feature vocabulary and pure transformations into `core/`.
3. Split the contracts and provider into `context/`, and move real adapter construction into the app-facing entry point.
4. Move query mechanics into `queries/` adapters behind narrow feature sources, and reactive decisions into `primitives/`.
5. Make `components/` render supplied values, and let `views/` compose primitives and components.
6. Update every consumer, including production code, tests, lazy route loaders, and tool renderers.
7. Register the layer globs with the ast-grep rules and run the checks.

## Review checklist

- Does each changed module's responsibility match its layer, beyond its path?
- Can `core/` run without Solid, generated transport types, or app setup?
- Is transport input decoded before feature logic and presentation use it?
- Are contracts and the provider free of production imports, with real adapters built in an explicit entry point?
- Does a missing provider fail clearly instead of reaching production services?
- Do reactive decisions depend on feature-owned sources rather than query adapters, generated responses, or a raw client?
- Does each new interface protect independent behavior rather than forward calls?
- Does context hold ambient capabilities, while instance data and host policy stay in props and callbacks?
- Do components render supplied values without querying, reading capabilities, or choosing navigation?
- Are enabled gates, background updates, pagination, entity changes, and owner cleanup preserved and tested where the change can affect them?
- Is the device switch only in the view's entry, with shared state above it?
