---
pr: 1194
title: "fix(canvas): render lists the editor saves as task-list in static text and exports"
date: 2026-12-12
area: "canvas"
crates:
  - "web"
  - "lexical-core"
paths:
  - "apps/web/src/features/block-canvas/core/text-codec.test.ts"
  - "apps/web/src/features/block-canvas/core/text-codec.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "packages/lexical-core/canvas-text.ts"
  - "postmortems/2026/2026-12-12-pr1194-render-lists-the-editor-saves-as-task-list-in-static-text-and-exports.md"
severity: user-facing
source: written
---

# fix(canvas): render lists the editor saves as task-list in static text and exports

[#1194](https://github.com/macro-inc/macro-internal/pull/1194)

## Symptom

Bulleted, numbered and checklist lists in a canvas text box vanished once the box left edit mode, and PNG exports of the canvas dropped them too.

## Root cause

The editor replaces ListNode with TaskListNode, which serializes as `task-list`. The read-only renderer (`StaticMarkdown`) only rendered nodes whose `__type` was `list`, so saved lists matched no renderer. The canvas alignment codec and `richTextPlainText` had the same `list`-only checks.

## Fix

Match lists with `$isListNode` (any ListNode subclass) in `StaticMarkdown`, and accept `task-list` beside `list` in the canvas text codec and `richTextPlainText`.

## How it was found

A user report; traced by reading the static render path canvas uses and the TaskListNode type.

## Prevention

Unit tests render saved `task-list` bullet, numbered, checklist and nested lists statically, and read and align task lists in the canvas codec. Match node classes (`$isListNode`) rather than type strings, which subclasses change.

## Prior art

- [#8810](https://github.com/macro-inc/macro/pull/8810): table cells allowed `list` but not `task-list`; the same type-string gap.
- [#7705](https://github.com/macro-inc/macro/pull/7705): introduced the TaskListNode replacement serialized as `task-list`.
