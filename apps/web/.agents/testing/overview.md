# Testing

Read when running web unit tests, deciding whether a change needs a test, or choosing where a test goes.

## Run

- **DO** run `bun run test [path]` from `apps/web`; it runs `vitest run --fsModuleCache --testTimeout=15000`.
- A file's path picks its Vitest project (`queries`, `graphql-cache`, `urql-solid`, `app`, …) and its environment in `vitest.config.ts`.
- The `app` project runs in the `vmForks` pool: each file gets a VM-context jsdom window whose `window` and `location` are non-configurable.
- **DO** fix a test that stubs `window` or `location` before adding it to `APP_DEFAULT_POOL`.
- **DON'T** add to `APP_DEFAULT_POOL` unless the test must stub `window`, `location`, or `gtag`, compare objects across realms, or load CommonJS packages a VM context can't link.
- **DO** delete `.cache/vitest-modules` on a stale `Cannot find module` after a rename (`VITEST_MODULE_CACHE_DIR` in CI).
- **DO** `await import(...)` a heavy, lazily loaded module the test reaches at the top of the file, so collection pays the cold load instead of a test's timeout:

```ts
// The IMAP form loads lazily the first time it opens; loading it cold takes
// longer than findBy*'s one second, so load it once during collection.
await import('@core/email-link/ImapConnectDialog');
```

## Decide whether to write a unit test

Most UI changes need no unit test; verify copy, spacing, classes, icons, and prop wiring in a real browser.
Write one only when it passes all three gates:

1. **Non-obvious failure:** it guards an invariant, edge case, or state transition a later change could silently break, and `tsc`, Biome, `oxlint`, or `ast-grep` can't catch it.
2. **Contract over wiring:** it asserts observable input-to-output behavior or state through real code, not that mocks were called in order or that certain JSX, classes, or copy rendered.
3. **Right layer:** Node or jsdom can actually reproduce the bug; layout, CSS, overflow, focus and scroll, pointer and touch gestures, or multi-provider composition need a real browser.

## Choose the file and layer

| Testing | Home | Mocks |
| --- | --- | --- |
| Pure logic: parsers, codecs, date math, sorting, dedup | `*.test.ts` beside the `core/` module | none |
| State machines, async races, generation fencing, cache and sync invariants | `*.test.ts` | injected dependencies; at most two IO-boundary mocks |
| Permission, tenant, and account isolation gates | `*.test.ts` | minimal boundary fakes |
| Headless reactive controllers under `createRoot` | `*.test.ts` | injected dependencies |
| Reusable `@ui` primitive or stateful control whose DOM-event logic can't be pure TS | `*.test.tsx` | no `vi.mock()` |
| Feature views, routes, sidebars, dialogs, overlays, responsive layout, focus | a browser suite: read [browser suites](browser-suites.md) | real browser |
| A static convention ("never import X from Y") | an ast-grep rule in `rules/ast-grep/` | none |

## Tests per feature layer

Test behavior at the layer that owns it, and replace its dependencies through the feature contract instead of module-mocking query factories, the current-user hook, or display resolvers.

| Layer | Test shape | Assert |
| --- | --- | --- |
| `core/` | plain Vitest with domain inputs | grouping, descriptions, date boundaries, unknown cases |
| decode, projection, `select` | wire fixtures passed to the pure adapter | domain output, missing versus empty, unsupported variants, malformed payloads |
| `queries/` adapters | `createRoot` with a fake client, disposed after each test | request variables, enabled gates, decoding, cursors, source lifecycle |
| `primitives/` | `createRoot` with fake feature sources and controlled data and status | loading, error, and ready decisions, background failures, pagination, changing inputs |
| composed views | a browser suite | flag gates, mounting, layout, navigation, focus |

- **DON'T** name GraphQL operations or build wire responses in a primitive test; drive it with a fake source, and verify wire behavior in the adapter's own tests.
- **DO** extend the feature's fake client for a new operation instead of assuming it is a complete client.
- **DO** check that the context and state modules import without production services, and that a missing provider fails clearly.

## Rules

- **DON'T** mount feature views, routes, sidebars, rails, or modals in `.test.tsx` by mocking collaborators; extract the decision into a pure `core/*.ts` function and test that in `.test.ts` (FE-55).
- **DON'T** assert CSS classes, inline styles, copy, or snapshot markup in unit tests (FE-55).
- **DO** pass collaborators as parameters instead of `vi.mock()`; never mock internal components, views, contexts, hooks, or routers, and keep IO-boundary mocks (service clients, Tauri IPC, storage, analytics) to two per file (FE-76 (testing)).
- **DON'T** read source files with `readFileSync` to check patterns, sleep on `setTimeout` promises, or fabricate fixtures with `as unknown as T` (FE-77 (testing)).
- **DO** assert observable behavior unconditionally in every test; skip mirrors of lookup tables, constants, and one-line wrappers (FE-78).
- **DON'T** create a new test file for one tiny helper; add the case to the module's existing test file, since each file pays module-graph startup.
- **DO** make a bug-fix test fail before the fix and pass after it.

```ts
// ❌ mocks half the app to check a click called two mocks
vi.mock('@app/signal/splitLayout', () => ({ globalSplitManager: () => mockSplit }));
it('focuses search on click', () => {
  render(() => <SearchRailButton />);
  fireEvent.click(screen.getByRole('button', { name: 'Search' }));
  expect(mockNav).toHaveBeenCalledWith({ viewId: 'search', shiftKey: false });
});

// ✅ the decision as a pure function in core/, tested in .test.ts
it('reuses the active split when Search is already open without Shift', () => {
  expect(resolveSearchAction({ activeView: 'search', shiftKey: false })).toEqual({
    kind: 'focus-active',
  });
});
```

## Check

`just check` from the repo root runs the ast-grep and `oxlint` test rules; changed test files must add no violations.
