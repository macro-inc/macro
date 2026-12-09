---
pr: 373
title: "fix(canvas): drop the raw HTML fields from the artifact and slide properties panels"
date: 2026-12-09
area: "canvas"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-canvas/browser-test/artifact.e2e.ts"
  - "apps/web/src/features/block-canvas/canvas-next.tsx"
  - "apps/web/src/features/block-canvas/components/artifact-inspector.tsx"
  - "apps/web/src/features/block-canvas/components/artifact-library-inspector.tsx"
  - "apps/web/src/features/block-canvas/components/element-properties.tsx"
  - "apps/web/src/features/block-canvas/context/artifact-library.ts"
  - "apps/web/src/features/block-canvas/primitives/create-artifact-editing.ts"
  - "apps/web/src/features/block-canvas/views/artifact-editor.tsx"
  - "apps/web/src/features/block-canvas/views/shared/canvas-inspector-parts.tsx"
  - "apps/web/src/features/block-canvas/views/slides-view.tsx"
  - "docs/agent-guide/canvas.md"
  - "postmortems/2026/2026-12-09-pr373-drop-the-raw-html-fields-from-the-artifact-and-slide-properties-panels.md"
severity: user-facing
source: written
---

# fix(canvas): drop the raw HTML fields from the artifact and slide properties panels

[#373](https://github.com/macro-inc/macro-internal/pull/373).

## Symptom

The right-hand properties panel showed a raw, unstyled HTML textarea: on a canvas
when an artifact is selected (plus a shared styles/components editor), and as
"Advanced / HTML" at the bottom of the Slides panel and the artifact editor.

## Root cause

The canvas copy came from the first sandboxed-artifact PRs. Its removal was
committed on the slide-transitions branch and shipped only inside that PR, which
never merged, so main kept it. The Deck block PR then added a second copy
(`ArtifactSourceField`) to the Slides panel and the artifact editor.

## Fix

Removed the HTML textarea from `ArtifactInspector`, deleted
`ArtifactLibraryInspector` and the context's unused `edit`, and deleted
`ArtifactSourceField` and `replaceSource`. AI writes artifact and slide source.

## How it was found

Reported from use; reproduced in the canvas browser fixtures and traced with
`git log -S` to the unmerged removal commit.

## Prevention

A cleanup bundled into a large feature PR waits on that PR: land small UI
removals as their own PR. The artifact browser spec no longer exercises the field.

## Prior art

Commit ef41e30281 on the slide-transitions branch (macro-inc/macro#10661, then
macro-internal#134): the same removal, never merged.
