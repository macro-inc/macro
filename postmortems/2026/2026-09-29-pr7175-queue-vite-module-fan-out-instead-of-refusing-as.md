---
pr: 7175
title: "fix(preview): queue Vite module fan-out instead of refusing as text/plain"
date: 2026-09-29
area: "preview"
crates:
  - "agent_preview"
  - "preview_gateway"
paths:
  - "crates/agent_preview/src/domain/service.rs"
  - "crates/agent_preview/src/inbound/http.rs"
  - "services/preview_gateway/README.md"
severity: user-facing
source: backfilled
---

# fix(preview): queue Vite module fan-out instead of refusing as text/plain

[#7175](https://github.com/macro-inc/macro/pull/7175), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

SharePreview of a Vite `bun run dev` cold load fails with `NS_ERROR_CORRUPTED_CONTENT` / `disallowed MIME type ("text/plain")` on module GETs.

Gateway refusals use a plain-string `PreviewError` body (`text/plain`). The per-preview stream semaphore used `try_acquire` with a 512 cap, so Vite's module fan-out (600+ deps alone) was rejected instead of queued — same failure mode as b7a5c2b23d.

## How it was found

_not recorded_

## Prevention

- [x] `SQLX_OFFLINE=true cargo test -p agent_preview` (22 passed)
- [ ] After `preview_gateway` deploy: SharePreview Vite, confirm modules load and HMR works


<div><a href="https://cursor.com/agents/bc-8224f760-b1b4-4cfa-9f7a-84b26d3d11b6?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-8224f760-b1b4-4cfa-9f7a-84b26d3d11b6&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
