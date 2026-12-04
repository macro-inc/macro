---
pr: 9019
title: "fix(sync-service): keep blame when a comment mark is added or removed"
date: 2026-10-28
area: "sync-service"
crates:
  - "sync-service"
paths:
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
severity: user-facing
source: backfilled
---

# fix(sync-service): keep blame when a comment mark is added or removed

[#9019](https://github.com/macro-inc/macro/pull/9019), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The markdown editor's blame tooltip showed the wrong author for text that had been commented on. MACRO-019f94e0-ee4c-7255-b8d7-0c19055f10ec

The tooltip reads one "last edited by" row per Lexical node. The sync service writes those rows from each imported update, crediting every node whose Loro containers the update touched to the peer who sent it. Adding a comment mark makes Lexical wrap the marked text in a `comment` node. The client's mirror writes that by deleting the text node and recreating it, with the same `$.id` and text, inside the comment node. A partial selection also splits the node. Removing the comment unwraps the text and merges the pieces back. All of those writes touch the author's text node, so the commenter (often the author of the neighbouring paragraph) took over its blame.

## Fix

```
update from client
  └─ touched_lexical_ids
       ├─ any op sets a node's type to "comment"            ─┐
       ├─ any MovableList delete removes a comment node      ─┴─▶ comment mark change: record no blame
       └─ otherwise: changed containers → nearest $.id (unchanged)
```

Deleted comment nodes are read from Loro's retained state: the delete op's `start_id` names the list item, its insert op names the container, and Loro still answers `type` for a deleted container.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
