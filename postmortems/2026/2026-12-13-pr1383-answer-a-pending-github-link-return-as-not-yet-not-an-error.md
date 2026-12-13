---
pr: 1383
title: "fix(integrations): answer a pending GitHub link return as not yet, not an error"
date: 2026-12-13
area: "integrations"
crates:
  - "source_native"
paths:
  - "crates/integrations/sources/source_native/src/lib.rs"
  - "crates/integrations/sources/source_native/src/test.rs"
  - "postmortems/2026/2026-12-13-pr1383-answer-a-pending-github-link-return-as-not-yet-not-an-error.md"
severity: internal
source: written
---

# fix(integrations): answer a pending GitHub link return as not yet, not an error

[#1383](https://github.com/macro-inc/macro-internal/pull/1383).

## Symptom

While a user had the GitHub link page open, every `complete_connect` poll from
the web logged an ERROR in production (about 68 per 6 hours), though nothing
had failed.

## Root cause

The native source answered a return from the GitHub link page with no link yet
as a `SourceRefusal::NotFound` error, so the `err` instrumentation on
`native.finish` logged ERROR on every poll. Its vendor sign-in return already
answered "not yet" as `Ok(None)`.

## Fix

`returned_from_link` answers `Ok(None)` while there is no link. The service
still answers the poll with a 404, so the web keeps polling.

## How it was found

Production error logs on the connect poll; #1242 fixed the same pattern for
the Macro Connect and Composio sources but not the native one.

## Prevention

`returning_before_the_link_is_made_is_pending_without_an_error` counts ERROR
events during a pending GitHub return and fails on the old code.

## Prior art

- [#1242](https://github.com/macro-inc/macro-internal/pull/1242): makes a
  pending connect poll a non-error answer for the Macro Connect and Composio
  sources and in the service; this applies the same to the native source.
