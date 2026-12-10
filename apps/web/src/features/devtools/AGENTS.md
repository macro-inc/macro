# features/devtools

## What it is

Devtools for Macro staff: a window, or a sheet on touch devices for tabs with
`phone: true`, that shows what sources report. Core: `src/lib/devtools/`.

## Scope

- Owns: the gate (`primitives/allowed.ts`), the window and panel (`components/`), installers
  (`install/<id>.ts`), tabs (`tabs/<id>/`), quick controls (`quick/`), `devtools.html` (`page/`).
- Not here: reporting from app code, and the channel to that page → `@app/lib/devtools`.

## Add a source

1. Write `install/<id>.ts` with `export default function install(): () => void`.
   It calls `registerDevtoolsSource({ id, title, snapshot, actions })`, reports
   with `devtoolsEvent(id, name, data)` and returns its cleanup.
2. `DevtoolsRoot` finds it by glob and runs it while the gate allows the user.
   A source without a tab gets the generic tab.

## Add a tab

1. Write `tabs/<id>/definition.ts` with `export default { id, title, order,
   component } satisfies DevtoolsTab` (`core/tab.ts`). `id` is the source id;
   `component` comes from `lazy()` in `@core/util/lazy`.
2. Show events with `components/EventTable.tsx`, JSON with `JsonTree.tsx`.
3. Add `apps/web/tests/ui/devtools/<id>/fixture.ts` and `<id>/<id>.browser.e2e.ts`.
4. Quick controls: `quick/controls/<id>.ts`, a pure `QuickSource` (`quick/registry.ts`).

## Rules

- Everything that crosses a `DevtoolsClient` is JSON.
- Events hold ids, names, sizes and durations. Never tokens, secrets, message
  or document bodies, or email addresses.
- On a hot path, build no event data when devtools is off:
  `if (devtoolsActive()) devtoolsEvent(...)`.
- A tab reaches its source only through its `DevtoolsClient`. It works on
  `local`, `remote` and `file` clients, or shows what is unavailable.
- Devtools code starts no telemetry spans. It reports its own failures with
  `Telemetry.error(error, { surface: 'devtools' })`.
- UI text is English literals, as in `features/settings/Admin.tsx`.
- Only `primitives/` may be imported from outside this feature: it ships in
  the startup bundle. The rest loads with `DevtoolsRoot`.
- Leave recording as it is while `useDevtoolsGate()` is `loading`:
  `setDevtoolsActive(false)` clears the latch.

## Checks

- From `apps/web`: `just test-devtools-browser <id>/` (Playwright, no backend).
