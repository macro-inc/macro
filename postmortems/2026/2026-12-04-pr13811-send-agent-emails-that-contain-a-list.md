---
pr: 13811
title: "fix(email): send agent emails that contain a list"
date: 2026-12-04
area: "email"
crates:
  - "lexical_client"
  - "lexical-core"
  - "lexical_service"
  - "rules"
paths:
  - "crates/lexical_client/src/parse_markdown.rs"
  - "crates/lexical_client/src/parse_markdown/test.rs"
  - "packages/lexical-core/nodes/TaskListNode.ts"
  - "packages/lexical-core/tests/list-transformers.test.ts"
  - "postmortems/2026/2026-12-04-pr13811-send-agent-emails-that-contain-a-list.md"
  - "rules/ast-grep-tests/__snapshots__/ts-lexical-core-headless-dom-snapshot.yml"
  - "rules/ast-grep-tests/ts-lexical-core-headless-dom-test.yml"
  - "rules/ast-grep/ts-lexical-core-headless-dom.yml"
  - "services/lexical_service/src/lib/error-handler.ts"
  - "services/lexical_service/src/lib/html.test.ts"
  - "services/lexical_service/src/lib/schemas.ts"
severity: user-facing
source: written
---

# fix(email): send agent emails that contain a list

[#13811](https://github.com/macro-inc/macro/pull/13811), merged 2026-12-04.

## Symptom

An agent sending an email whose Markdown body held any list (numbered,
bulleted or a check list) got "Failed to render the email body: the lexical
service answered 500 Internal Server Error", and nothing was sent. Bodies
without a list sent fine.

## Root cause

The lexical service renders the body headless under Bun, installing only
linkedom's `window`, `document`, `DOMParser` and `MutationObserver` as
globals. Every list is a `TaskListNode`, whose `exportDOM` checked
`element instanceof HTMLElement` to strip the editor's task-list bar. Bun has
no `HTMLElement` global, so the export threw `ReferenceError` and the `/html`
endpoint answered 500. The service's tests rendered headings, links and
tables but no list.

## Fix

`TaskListNode.exportDOM` uses Lexical's `isHTMLElement`, which checks
`nodeType` instead of a global class, so lists export as real `<ol>`/`<ul>`
headless and the editor's copied HTML still drops the bar. No other node on
the export path touches a DOM global. The service's error body now names the
error class (never its message), and `lexical_client` appends it to the error
its `markdown_to_html` span records, so a failed render says why.

## How it was found

A user report of agent emails refused on send, then 53 errored
`markdown_to_html` spans on agent-harness-service since 2026-11-20, all a
bare 500. Rendering list bodies through `markdownToHtml` under Bun, and
through the production bundle, reproduced the `ReferenceError`.

## Prevention

`services/lexical_service/src/lib/html.test.ts` renders numbered, bulleted
and check lists, bold in an item, a bare URL, an emoji heading, `$1.00` and
an escaped `\-`; the list cases fail without the fix. The ast-grep rule
`ts-lexical-core-headless-dom` blocks `instanceof` a DOM class inside
lexical-core's `createDOM`, `exportDOM` and `importDOM`.
`packages/lexical-core/tests/list-transformers.test.ts` keeps the bar out of
copied HTML.

## Prior art

- [#6280](https://github.com/macro-inc/macro/pull/6280): added `/html` and its linkedom shim, tested on tables and links but no list.
- [#7705](https://github.com/macro-inc/macro/pull/7705): added the `instanceof HTMLElement` check to `TaskListNode.exportDOM`; shared node DOM hooks also run headless.
