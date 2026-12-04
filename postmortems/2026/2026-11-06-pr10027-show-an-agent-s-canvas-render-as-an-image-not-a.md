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
source: backfilled
---

# fix(canvas): show an agent's canvas render as an image, not a "Deleted" mention

[#10027](https://github.com/macro-inc/macro/pull/10027), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

An agent in code mode rendered a canvas with `canvas.render()` and put the image in its reply as `<m-document-mention>` with `blockName: "image"` and the render's static file id. A static file is not a document, so the chip resolved as "Deleted". The same reply linked the canvas under `/app/md/<id>`, because `Canvas.webUrl()` used `Document.webUrl()`, which always builds `/app/md/`. The web app opens that route in the markdown block.

## Fix

- `StaticImage.toMarkdown(alt?)` returns the `<m-image>` tag channel images already use (static-file source, intrinsic size, 400×400 fit). `toJSON()` carries it as `markdown`, so a program that returns an image hands the model the exact line to paste. A lexical-core test parses this exact markup, so the two formats can't drift.
- `Canvas.webUrl()` returns `/app/canvas/<id>`. `Document.webUrl()` uses the route of a native file type (`md`, `canvas`, `spreadsheet`) once the document's detail has loaded, and keeps `/app/md/` before that.
- Mention rules (`crates/prompt/src/mentions.rs`): a static image is a file, shown with its `markdown` or an `<m-image>` tag. The image document mention is only for images stored as documents. Canvases get their own `blockName: "canvas"`.
- `render` docs, the SDK README and AGENTS.md, and the agent guide describe the new behaviour.

Decisions: `createCanvas()` still returns a `Document`, so this PR doesn't change its public type. Its link is right once its detail is loaded, and `document.canvas().webUrl()` is always right. The fix keeps the static image rather than adding a canvas mention, because the reply asked for the picture.

MACRO-4963

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/lexical-core/tests/generated-image.test.ts`
- `packages/sdk/src/entities/images/namespace.test.ts`
- `packages/sdk/tests/canvas.test.ts`

## Prior art

_not recorded_
