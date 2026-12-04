---
pr: 7899
title: "fix(dss): load the document before internal routes that need it"
date: 2026-10-11
area: "dss"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/src/api/internal.rs"
severity: user-facing
source: backfilled
---

# fix(dss): load the document before internal routes that need it

[#7899](https://github.com/macro-inc/macro/pull/7899), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

`DocumentAccessExtractor` and several handlers read `Extension<DocumentBasic>`, which is inserted by the `ensure_document_exists` middleware. If that extension is missing, the extractor returns `ExtractorError::Internal`, a 500. The public documents router applies the middleware to every route that needs it. The internal router applies it only to `/documents/{document_id}/basic`, so these internal routes can never succeed:

| Internal route | Needs `DocumentBasic` via |
| --- | --- |
| `GET /documents/{id}/{version}/key` | extractor + `Extension` |
| `GET /documents/{id}/{version}` | extractor |
| `GET /documents/{id}/export` | extractor + `Extension` |
| `GET /documents/{id}/text` | extractor |
| `GET /documents/{id}/location` | extractor + `Extension` |
| `GET /documents/{id}/permissions` | extractor |
| `GET /documents/{id}/full_pdf_modification_data` | `Extension` |
| `PUT /documents/{id}` | extractor + `Extension` |

Only `/key` gets traffic today. The others are latent bugs with the same cause.

## Fix

Apply `ensure_document_exists_middleware` to those internal routes, matching `api/documents.rs`. Authorization is unchanged: the handlers still enforce their own `MacroAuthorizationExtractor` / `DocumentAccessExtractor` requirements. A missing document now returns 404 from the middleware instead of a 500.

This is low risk: without the layer, each of these routes fails on every request, so there is no working behavior to regress.

## How it was found

_not recorded_

## Prevention

- `SQLX_OFFLINE=true cargo clippy -p document_storage_service -- -D warnings -D clippy::disallowed_methods`: OK.
- `just check`: OK.
- The service has no router-level tests (`ApiContext` is only assembled in `server.rs`), so there is no automated request test here. After deploy, the route's status codes should show 200/404 instead of 500.


<div><a href="https://cursor.com/agents/bc-d4e751dc-2517-565e-80ee-69d46364d6ea?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-d4e751dc-2517-565e-80ee-69d46364d6ea&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
