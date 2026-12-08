---
description: "Keep web unit tests focused and browser coverage in CI-wired suites. Avoid internal UI mocks, test Vite module stubs, style assertions, sleeps, and type laundering."
paths:
  - "apps/web/**/*.test.ts"
  - "apps/web/**/*.test.tsx"
  - "apps/web/src/**/*browser-test*/**"
  - "apps/web/src/**/*.browser.e2e.*"
  - "apps/web/src/**/*.app.e2e.*"
  - "apps/web/src/**/vite*.config.*"
  - "apps/web/tests/**"
  - "apps/web/vite*.config.*"
  - "packages/**/*.test.ts"
  - "packages/**/*.test.tsx"
globs: "apps/web/**/*.test.ts,apps/web/**/*.test.tsx,apps/web/src/**/*browser-test*/**,apps/web/src/**/*.browser.e2e.*,apps/web/src/**/*.app.e2e.*,apps/web/src/**/vite*.config.*,apps/web/tests/**,apps/web/vite*.config.*,packages/**/*.test.ts,packages/**/*.test.tsx"
alwaysApply: false
---

# Web tests

Mock-heavy jsdom tests and trivial implementation mirrors bloat CI compute,
flake, and churn on refactors without catching real regressions. Read the
`writing-typescript-unit-tests` skill before adding or editing `.test.ts` or `.test.tsx` files.
Details: [testing](../../../apps/web/.agents/testing/overview.md).

- **FE-55** Keep `.test.tsx` rare: allow it only for unmocked reusable `@ui`
  primitives or stateful interactive controls whose DOM-event reactivity cannot
  be tested in pure `.ts`. Never mount feature views, routes, sidebars, rails,
  or modals in `.test.tsx` by mocking collaborators — extract pure logic to
  `core/*.ts` for `.test.ts` and follow FE-81 for UI interactions.
  Never assert CSS classes, inline styles, copy, or
  snapshot markup in unit tests. Enforced by ast-grep
  `tsx-test-no-module-mocking` and `tsx-test-no-style-or-class-assert`.
- **FE-76** Prefer explicit dependency injection over `vi.mock()` in `.test.ts`.
  Never mock internal UI components, views, contexts, hooks, or routers; keep
  external IO-boundary mocks (service clients, Tauri IPC, storage, analytics)
  to at most 2 per file. Enforced by ast-grep `ts-test-no-internal-ui-mock`.
- **FE-77** No source-text grep tests (`readFileSync` on `.ts`/`.tsx`/`.css`),
  promise-based sleeps (`new Promise((r) => setTimeout(r, ...))`), or chained
  type assertions (`as unknown as T` / `as any as T`) in unit tests. Structural
  checks belong in `rules/ast-grep/` (see `.agents/rules/checks.md`), async
  coordination uses deterministic signals/clocks, and fixtures use narrow typed
  inputs. Enforced syntactically by ast-grep `ts-`/`tsx-test-no-source-grep` and
  `ts-`/`tsx-test-no-sleep` on `src/` unit tests, and
  `ts-`/`tsx-test-no-chained-type-assertion` across `apps/web` and `packages`.
- **FE-78** Every unit test must unconditionally assert observable behavior
  (contract over mock-call wiring), skip static lookup-table/constant mirrors,
  and avoid creating fragmented micro-files for one-line helpers. Enforced in
  part by `oxlint` `vitest/*` rules (`apps/web/.oxlintrc.json`, run on
  `apps/web` in CI and on touched `apps/web`, `apps/marketing`, and `packages`
  files in `just check`).
- **FE-81** Add browser specs to CI-wired suites in `apps/web/tests/` or verify
  the running app with `just run_local` or the `local-preview` skill. Never add
  `*browser-test*/` directories, including HTML roots, or `*.browser.e2e.*` /
  `*.app.e2e.*` specs under `apps/web/src/`. Test Vite configs must preserve the
  app's module graph. Use shared config and explicit dependency injection.
  Enforced by ast-grep and `web_browser_test_layout.py`.

Check: `just check` passes (`ast-grep` and `oxlint` report zero new violations
on changed test files), and every added or kept test satisfies the 3-part gate
in `writing-typescript-unit-tests`.
