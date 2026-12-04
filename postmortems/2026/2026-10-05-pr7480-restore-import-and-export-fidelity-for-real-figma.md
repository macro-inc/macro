---
pr: 7480
title: "fix(fig): restore import and export fidelity for real Figma files"
date: 2026-10-05
area: "fig"
crates:
  - "fig_engine"
  - "web"
paths:
  - "apps/web/src/features/block-fig/browser-test/README.md"
  - "apps/web/src/features/block-fig/browser-test/collab-fixture.tsx"
  - "apps/web/src/features/block-fig/browser-test/collaboration.browser.e2e.ts"
  - "apps/web/src/features/block-fig/browser-test/fig-design-ui.browser.e2e.ts"
  - "apps/web/src/features/block-fig/browser-test/fig-viewer.browser.e2e.ts"
  - "apps/web/src/features/block-fig/browser-test/fixture.tsx"
  - "apps/web/src/features/block-fig/browser-test/memory-sync.ts"
  - "apps/web/src/features/block-fig/browser-test/text-editing.browser.e2e.ts"
  - "apps/web/src/features/block-fig/components/session-notice.tsx"
  - "apps/web/src/features/block-fig/components/viewer-toolbar.tsx"
  - "apps/web/src/features/block-fig/context/fig-viewer-context.tsx"
  - "apps/web/src/features/block-fig/core/collab-entries.test.ts"
  - "apps/web/src/features/block-fig/core/collab-entries.ts"
  - "apps/web/src/features/block-fig/core/rotation.test.ts"
  - "apps/web/src/features/block-fig/core/rotation.ts"
  - "apps/web/src/features/block-fig/core/shortcuts.ts"
  - "apps/web/src/features/block-fig/fig-block.tsx"
  - "apps/web/src/features/block-fig/primitives/create-fig-editor.ts"
  - "apps/web/src/features/block-fig/queries/fig-collab.ts"
  - "apps/web/src/features/block-fig/queries/fig-sharing.ts"
  - "apps/web/src/features/block-fig/views/fig-viewer.tsx"
  - "apps/web/src/features/block-fig/views/layers-panel.tsx"
  - "apps/web/src/features/block-fig/views/viewer-canvas.tsx"
  - "apps/web/src/lib/core/fig-engine/client.ts"
  - "crates/fig_engine/README.md"
  - "crates/fig_engine/src/collab.rs"
  - "crates/fig_engine/src/collab/codec.rs"
  - "crates/fig_engine/src/collab/codec/read.rs"
  - "crates/fig_engine/src/collab/codec/write.rs"
  - "crates/fig_engine/src/collab/test.rs"
  - "crates/fig_engine/src/decode.rs"
  - "crates/fig_engine/src/decode/assets.rs"
  - "crates/fig_engine/src/decode/assets/test.rs"
  - "crates/fig_engine/src/document.rs"
  - "crates/fig_engine/src/document/test.rs"
  - "crates/fig_engine/src/edit.rs"
  - "crates/fig_engine/src/edit/design/variables.rs"
  - "crates/fig_engine/src/edit/flip/test.rs"
  - "crates/fig_engine/src/edit/layout/settings.rs"
  - "crates/fig_engine/src/edit/layout/test.rs"
  - "crates/fig_engine/src/edit/library/import.rs"
  - "crates/fig_engine/src/edit/test.rs"
  - "crates/fig_engine/src/export/pdf.rs"
  - "crates/fig_engine/src/inspect.rs"
  - "crates/fig_engine/src/lib.rs"
  - "crates/fig_engine/src/library.rs"
  - "crates/fig_engine/src/model.rs"
  - "crates/fig_engine/src/model/geom.rs"
  - "crates/fig_engine/src/model/paint.rs"
  - "crates/fig_engine/src/render.rs"
  - "crates/fig_engine/src/render/effects.rs"
  - "crates/fig_engine/src/render/paint.rs"
  - "crates/fig_engine/src/render/pattern.rs"
  - "crates/fig_engine/src/render/pattern/test.rs"
  - "crates/fig_engine/src/render/test.rs"
  - "crates/fig_engine/src/render/test/fidelity.rs"
  - "crates/fig_engine/src/render/test/groups.rs"
  - "crates/fig_engine/src/render/test/stroke_order.rs"
  - "crates/fig_engine/src/save.rs"
  - "crates/fig_engine/src/save/test.rs"
  - "crates/fig_engine/src/scene.rs"
  - "crates/fig_engine/src/scene/test.rs"
  - "crates/fig_engine/src/scene/variables.rs"
  - "crates/fig_engine/src/scene/variables/test.rs"
  - "crates/fig_engine/src/svg.rs"
  - "crates/fig_engine/src/testing/design_system.rs"
  - "crates/fig_engine/src/variables.rs"
  - "crates/fig_engine/src/wasm.rs"
  - "crates/fig_engine/tests/fixtures/design-system.fig"
  - "crates/fig_engine/tests/fixtures/variables.fig"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(fig): restore import and export fidelity for real Figma files

[#7480](https://github.com/macro-inc/macro/pull/7480), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-fig/browser-test/README.md`
- `apps/web/src/features/block-fig/browser-test/collab-fixture.tsx`
- `apps/web/src/features/block-fig/browser-test/collaboration.browser.e2e.ts`
- `apps/web/src/features/block-fig/browser-test/fig-design-ui.browser.e2e.ts`
- `apps/web/src/features/block-fig/browser-test/fig-viewer.browser.e2e.ts`
- `apps/web/src/features/block-fig/browser-test/fixture.tsx`
- `apps/web/src/features/block-fig/browser-test/memory-sync.ts`
- `apps/web/src/features/block-fig/browser-test/text-editing.browser.e2e.ts`
- `apps/web/src/features/block-fig/core/collab-entries.test.ts`
- `apps/web/src/features/block-fig/core/rotation.test.ts`
- `crates/fig_engine/tests/fixtures/design-system.fig`
- `crates/fig_engine/tests/fixtures/variables.fig`

## Prior art

_not recorded_
