---
description: "Module layout, layering, and TypeScript conventions."
paths:
  - "apps/web/**"
  - "packages/**"
globs: "apps/web/**,packages/**"
alwaysApply: false
---

# Frontend architecture and TypeScript

Contracts and incidents:
[reference](../../../apps/web/docs/reactivity-and-data-reference.md#architecture).

- **FE-16** Keep modules single-purpose: feature logic out of generic utils, generic and
  collaboration logic free of feature specifics, styling out of business logic.
- **FE-17** Reuse shared utilities and primitives (`removeNodeAndRestoreSelection`,
  Kobalte) before hand-rolling; re-implementations bring back fixed bugs.
- **FE-18** Within a package, import relatively, never through its own barrel file.
- **FE-19** Trust `match` narrowing; a manual `Extract<>` alias is redundant.
- **FE-20** Exhaustive branching uses `match(...).exhaustive()` from `ts-pattern`, never
  a hand-written `switch`.
- **FE-21** No `any`: proper types, or `unknown` with type guards.
- **FE-31** Never cast to `ItemType`, a service `EntityType`, or
  `EntityReference['entity_type']`: parse with `stringToItemType` or `parseEntityType`
  (ast-grep `ts-/tsx-no-item-type-cast`, CI error).
- **FE-33** New features and restructures use the
  [layered feature architecture](../../../docs/architecture/frontend-features.md)
  (reference: `features/activity`): `core/` pure types and functions, `queries/` wire
  adapters and query factories, `primitives/` reactive state and actions without JSX,
  `components/` presentation from props, `views/` use-case composition, `context/`
  feature-owned capability contracts. Primitives and adapters depend on those
  contracts, views on primitives and components; core stays independent. `context/` has
  no production imports or fallback, a view supplies real adapters, and components
  import only context display types. Register adopting feature paths in both language
  variants of every feature rule (ast-grep `ts-/tsx-feature-*`, warnings).
- **FE-71** A primitive owns real logic or is shared; one component's local UI state
  stays in that component.
- **FE-73** No directory for a single file: put it beside its only consumer or in an
  existing sibling folder, and group small related files in one folder. FE-33 layer
  directories are exempt.
- **FE-34** Legacy block state is adapter-boundary code: add no `useBlock*`,
  `createBlock*`, block-scoped signal, store, memo, resource, or permission dependency.
  A block adapter reads legacy state once into a feature context or props; never add a
  `<Block>` wrapper to satisfy a missing dependency: descendants stay mountable without it.
- **FE-47** Blocks are legacy: `definition.ts` only registers and lazy-loads, the
  `<name>-block.tsx` adapter translates block state once, and behavior lives in the
  feature layers. Add no block-level abstractions; move logic out of blocks.
- **FE-56** Tauri IPC promises follow FE-13 in teardown too: start an unlisten with
  `fireAndForget(unlisten(), surface)` (its promise is invisible to the lint); a channel
  `onmessage` handler never throws, or Tauri stalls the channel (ast-grep
  `ts-/tsx-tauri-ipc-promise-handled`, CI error).

## TypeScript

- Typed arrays for independently enabled UI features, not parallel boolean props.
- `import type`, never inline `import('module').Type`; types live at module scope.
- Module-level value constants are `SCREAMING_SNAKE_CASE` (except schema definitions);
  functions and locals are `camelCase`.
- Early returns or named variables, not nested ternaries.
