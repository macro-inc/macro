---
pr: 10027
title: "fix(canvas): show an agent's canvas render as an image, not a \"Deleted\" mention"
date: 2026-11-06
area: "canvas"
crates:
  - "lexical-core"
  - "prompt"
  - "sdk"
paths:
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mentions.rs"
  - "docs/agent-guide/ai-chat.md"
  - "packages/lexical-core/tests/generated-image.test.ts"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/README.md"
  - "packages/sdk/src/entities/canvases/canvas.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/images/image.ts"
  - "packages/sdk/src/entities/images/namespace.test.ts"
  - "packages/sdk/tests/canvas.test.ts"
severity: user-facing
source: enriched
---

# fix(canvas): show an agent's canvas render as an image, not a "Deleted" mention

[#10027](https://github.com/macro-inc/macro/pull/10027), merged 2026-11-06.

## Symptom

An agent's rendered canvas appeared as a Deleted mention, and its canvas link opened in the Markdown viewer.

## Root cause

The response treated a static-file ID as a document mention. `Canvas.webUrl()` inherited `Document.webUrl()`'s Markdown route.

## Fix

`StaticImage.toMarkdown` emits the image tag and exposes it in serialized output. `Canvas.webUrl()` uses the canvas route, and the prompt distinguishes static images from documents.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/generated-image.test.ts` parses the generated markup. `packages/sdk/src/entities/images/namespace.test.ts` and `packages/sdk/tests/canvas.test.ts` cover SDK image and route behavior.

## Prior art

None found.
