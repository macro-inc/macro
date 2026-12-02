---
description: "Web TypeScript unit tests (.test.ts / .test.tsx) must pass the 3-part usefulness gate, ban module mocking in .test.tsx, and avoid internal UI mocks, style assertions, sleeps, and type laundering."
paths:
  - "apps/web/**/*.test.ts"
  - "apps/web/**/*.test.tsx"
  - "packages/**/*.test.ts"
  - "packages/**/*.test.tsx"
globs: "apps/web/**/*.test.ts,apps/web/**/*.test.tsx,packages/**/*.test.ts,packages/**/*.test.tsx"
alwaysApply: false
---

# Write high-signal TypeScript unit tests

Mock-heavy jsdom tests and trivial implementation mirrors bloat CI compute,
flake, and churn on refactors without catching real regressions. Read the
`writing-typescript-unit-tests` skill before adding or editing `.test.ts` or
`.test.tsx` files.

- **FE-55** Keep `.test.tsx` rare: allow it only for unmocked reusable `@ui`
  primitives or stateful interactive controls whose DOM-event reactivity cannot
  be tested in pure `.ts`. Never mount feature views, routes, sidebars, rails,
  or modals in `.test.tsx` by mocking collaborators — extract pure logic to
  `core/*.ts` for `.test.ts` and cover real UI interactions in backend-free
  Playwright `browser-test/`. Never assert CSS classes, inline styles, copy, or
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

Check: `just check` passes (`ast-grep` and `oxlint` report zero new violations
on changed test files), and every added or kept test satisfies the 3-part gate
in `writing-typescript-unit-tests`.
