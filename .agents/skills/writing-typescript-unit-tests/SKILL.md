---
name: writing-typescript-unit-tests
description: Use when writing TypeScript unit tests (.test.ts or .test.tsx), deciding whether a change needs a unit test, or auditing/refactoring existing web tests. Covers the 3-part usefulness gate, the .test.tsx module-mocking ban, dependency injection over vi.mock(), and when to use Playwright browser tests instead.
---

# Writing TypeScript unit tests

Most UI changes do not need a unit test, and a bad unit test is worse than no
test: it burns CI compute, flakes, and breaks on harmless refactors without
catching real regressions.

## Start here: should you write a unit test at all?

Default to **no** for UI tweaks (copy, labels, spacing, CSS classes, icon
choices, showing or hiding elements, wiring props between components). Verify
those in a real browser instead.

Write a `.test.ts` or `.test.tsx` unit test **only when it passes all three
gates**:

1. **Non-obvious failure mode:** Guards a real invariant, edge case, or state
   transition that a reasonable future change could silently break — and that
   `tsc`, Biome, `oxlint`, or `ast-grep` cannot catch.
2. **Contract over wiring:** Asserts observable input-to-output behavior or state
   transitions through real code, never that mocked collaborators were called
   in a particular sequence or that specific internal JSX/classes/copy rendered.
3. **Right layer for Vitest:** Node or jsdom can actually falsify the bug.
   Anything depending on layout, CSS, overflow, focus/scroll anchoring,
   pointer/touch gestures, or multi-provider app composition needs a real
   browser. Use a CI-wired Playwright suite in `apps/web/tests/` or verify the
   running app with `just run_local` or the `local-preview` skill.

## Choose the right file and layer

| What you are testing | Right home | Environment / mocks |
| --- | --- | --- |
| Pure domain logic, parsers, codecs, serializers, math, sorting/dedup | `*.test.ts` next to `core/` or utility | Node, **0 mocks** |
| State machines, async races, generation fencing, cache/sync/filter invariants | `*.test.ts` | Node, explicit dependency injection (`<= 2` IO-boundary mocks only if unavoidable) |
| Security, permission, and tenant/account isolation gates | `*.test.ts` | Node, minimal boundary fakes |
| Headless reactive controllers (`createRoot`) | `*.test.ts` | Node/jsdom, explicit DI |
| Reusable `@ui` primitive or stateful control whose DOM-event logic cannot be pure TS | `*.test.tsx` | jsdom, **0 `vi.mock()`** |
| Feature views, routes, sidebars, rails, dialogs, overlays, responsive layout, focus/scroll | CI-wired Playwright suite in `apps/web/tests/`, or local-app verification | Real browser |
| Cross-file static convention ("never import X from Y") | `rules/ast-grep/` (see `.agents/rules/checks.md`) | `ast-grep` (`just check` + CI) |

## What to write (high-ROI patterns)

- **Pure logic, parsers, and codecs** (`.test.ts`, 0 mocks): search query
  parsing, binary/document codecs (XLSX, Lexical, Markdown), date/recurrence
  math, URL/mention parsing, complex grouping/dedup rules with tricky edge
  cases.
- **State machines, concurrency, and cache/sync invariants** (`.test.ts`):
  out-of-order async settlement, generation fencing, optimistic-update rollback,
  retry/idempotency, filter/retirement invariants over recorded corpora.
- **Security and access boundaries** (`.test.ts`): CRM/tenant/guest/permission
  predicates where a silent regression has high blast radius.
- **Unmocked headless UI primitives** (`.test.ts` with `createRoot`, or
  unmocked `.test.tsx` only when Solid reactivity plus DOM events *are* the
  logic): hotkey engine, range selection, virtualizer/navigation controllers.

## What NOT to write

- **Mocked `.test.tsx` view or shell tests:** Never use `vi.mock()` or
  `vi.doMock()` in a `.test.tsx` file (enforced by `tsx-test-no-module-mocking`).
  If mounting a component requires mocking contexts, routers, hooks, or sibling
  components, extract the decision logic into a pure module under `core/` and
  test that in `.test.ts`. Verify the real UI interaction in a browser.
- **Feature-local browser harnesses:** Keep `*browser-test*/` directories and
  `*.browser.e2e.*` / `*.app.e2e.*` files out of `apps/web/src/` (FE-81).
  Use the shared Vite config for browser suites and pass dependencies
  explicitly. Keep module substitutions through `resolve.alias` or
  `resolveId` out of test Vite configs.
- **Mocking internal UI/app modules in `.test.ts`:** Never `vi.mock()`
  components, views, contexts, hooks, or routers (enforced by
  `ts-test-no-internal-ui-mock`). Pass narrow collaborator functions/ports as
  parameters instead of patching the module graph; keep external IO-boundary
  mocks (service clients, Tauri IPC, storage, analytics) to at most 2 per file.
- **Mock-call tautologies:** Don't stub dependencies just to assert
  `expect(mockFn).toHaveBeenCalledWith(...)` mirroring the implementation
  line-for-line.
- **Implementation mirrors and trivial wrappers:** Don't test static lookup
  tables, enum-to-label switches, self-referential constant objects, or
  one-line ternaries.
- **UI copy, CSS class, inline style, or icon assertions in jsdom:** Never
  assert `className`, `classList`, `toHaveClass`, `.style`, `getComputedStyle`,
  or `toHaveStyle` in `.test.tsx` (enforced by
  `tsx-test-no-style-or-class-assert`).
- **Source-text grep tests:** Never `readFileSync` `.ts`/`.tsx`/`.css` source
  files in unit tests to check imports or patterns (enforced by
  `ts-test-no-source-grep` / `tsx-test-no-source-grep`). Put structural checks
  in `rules/ast-grep/`.
- **Wall-clock sleeps and polling:** Never write
  `new Promise((r) => setTimeout(r, ...))` or real-clock date assumptions
  (enforced by `ts-test-no-sleep` / `tsx-test-no-sleep`). Use real sync
  primitives, explicit deferred promises, or deterministic injected clocks.
- **Type-laundered fake objects:** Never use `as unknown as T` or `as any as T`
  to fabricate partial mocks (enforced by `ts-test-no-chained-type-assertion` /
  `tsx-test-no-chained-type-assertion`). Construct typed fixtures or narrow the
  function's input interface to only the fields it needs.
- **Fragmented micro-files:** Don't create a new 20-line `.test.ts` file for
  one tiny helper — each Vitest file pays module-graph startup overhead. Either
  skip it if trivial or add the case to the module's existing `.test.ts`.
- **Assertion-less, conditional, or commented-out tests:** Every test must
  unconditionally assert real behavior (enforced by `oxlint` `vitest/*` rules).

## Refactoring pattern: extract pure seams instead of mocking views

Bad — mocks half the app in jsdom just to verify a click calls two mocks:

```tsx
vi.mock('@app/signal/splitLayout', () => ({ globalSplitManager: () => mockSplit }));
vi.mock('@components/app/app-sidebar/sidebar', () => ({ navigateToSidebarView: mockNav }));
vi.mock('@app/features/next-soup/soup-view/search-controllers', () => ({ requestSearchFocus: mockFocus }));

it('focuses search on click', () => {
  render(() => <SearchRailButton />);
  fireEvent.click(screen.getByRole('button', { name: 'Search' }));
  expect(mockNav).toHaveBeenCalledWith({ viewId: 'search', shiftKey: false });
});
```

Test the decision in `.test.ts` with explicit inputs. Verify layout and focus
in the running app or a CI-wired Playwright suite.

```ts
// core/search-navigation.ts -> core/search-navigation.test.ts
it('reuses the active split when Search is already open without Shift', () => {
  expect(resolveSearchAction({ activeView: 'search', shiftKey: false })).toEqual({
    kind: 'focus-active',
  });
  expect(resolveSearchAction({ activeView: 'search', shiftKey: true })).toEqual({
    kind: 'open-split',
    viewId: 'search',
  });
});
```

## Checklist before committing a new or edited test

- [ ] Passes all three gates (non-obvious failure mode, contract over wiring, right layer).
- [ ] Lives in `.test.ts` (Node) unless testing an unmocked `@ui` primitive or stateful DOM control.
- [ ] Zero `vi.mock()` in `.test.tsx`; zero internal UI/context/hook mocks and `<= 2` IO-boundary mocks in `.test.ts`.
- [ ] Fails before a bug fix and passes after it.
- [ ] Clean under `just check` (`ast-grep`, Biome, and `oxlint`).
