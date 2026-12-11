---
pr: 680
title: "fix(citations): answer only callers who may view the cited document"
date: 2026-12-10
area: "citations"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/cognition/api/citations.rs"
  - "services/agent_harness_service/src/cognition/api/citations/test.rs"
  - "services/agent_harness_service/src/cognition/fixtures/citations.sql"
severity: user-facing
source: written
---

# fix(citations): answer only callers who may view the cited document

[#680](https://github.com/macro-inc/macro-internal/pull/680).

## Symptom

`GET /citations/{id}` answered any caller, signed in or not, with the stored
text part: the id of the document it points into and the page rectangle.

## Root cause

The handler took an optional sign-in only to log who asked, then returned the
part by id. Nothing tied the read to the document the part belongs to.

## Fix

The handler rejects a bad credential first, loads the part and its document,
then runs `DocumentAccessExtractor<ViewAccessLevel>`, so a caller gets a
citation exactly when they may view its document (grants, link sharing,
owner-only once deleted). A refusal reads the same as an unknown id (404), and
a bad credential gets 401 either way, so ids cannot be probed. The span records
citation and document ids and the access outcome, no longer the caller.

## How it was found

Code reading.

## Prevention

`citations/test.rs` covers owner, view grant, stranger, anonymous, public link,
deleted and deleted-public documents, internal service, unknown id and a bad
credential against a real database; four of its cases fail on the old handler.

## Prior art

- macro-inc/macro#5090: publicly shared chats are viewable without
  sign-in, so anonymous citation reads into public documents stay allowed.
- macro-inc/macro#13960: a viewer check, not a relationship check, is
  right when a user opens a pointer into an entity.
