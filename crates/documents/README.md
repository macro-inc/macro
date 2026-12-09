# crates/documents

## What it is

Documents: the document domain (blocks, uploads, conversions, sharing), collaborative surfaces, the native sync service domain (`document_sync`) and its router, static files, and Lexical mention extraction. The Cloudflare sync worker itself stays in `services/sync_service`.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`artifacts`](artifacts/AGENTS.md) | Artifact publishing, immutable versions, and isolated frames. |
| [`artifacts/core`](artifacts/core/AGENTS.md) | Publishing, version contracts, tokens, and content policy. |
| [`artifacts/inbound`](artifacts/inbound/AGENTS.md) | Artifact API and content HTTP routers. |
| [`artifacts/outbound`](artifacts/outbound/AGENTS.md) | PostgreSQL, document bucket, and rollout adapters. |
| [`collab_surface`](collab_surface/AGENTS.md) | Part of Documents (and other features that embed collaborative markdown): stable ids for arbitrary collaborative markdown surfaces, each backed by its own Loro CRDT … |
| [`collab_surface/core`](collab_surface/core/AGENTS.md) (package `collab_surface_core`) | Part of `collab_surface`: the domain: models, ports and services. No I/O. |
| [`collab_surface/inbound`](collab_surface/inbound/AGENTS.md) (package `collab_surface_inbound`) | Part of `collab_surface`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`collab_surface/outbound`](collab_surface/outbound/AGENTS.md) (package `collab_surface_outbound`) | Part of `collab_surface`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`document_sync`](document_sync/AGENTS.md) | Part of the Documents (collaborative editing/sync) feature — a hex crate defining the sync service's domain ports and an axum router shim, used by … |
| [`document_sync/core`](document_sync/core/AGENTS.md) (package `document_sync_core`) | Part of `document_sync`: the domain: models, ports and services. No I/O. |
| [`document_sync/inbound`](document_sync/inbound/AGENTS.md) (package `document_sync_inbound`) | Part of `document_sync`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`document_sync_router`](document_sync_router/AGENTS.md) | Document sync routing library hosted by DSS at `/sync/ws`. |
| [`document_sync_router/core`](document_sync_router/core/AGENTS.md) (package `document_sync_router_core`) | Part of `document_sync_router`: the domain: models, ports and services. No I/O. |
| [`document_sync_router/inbound`](document_sync_router/inbound/AGENTS.md) (package `document_sync_router_inbound`) | Part of `document_sync_router`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`document_sync_router/outbound`](document_sync_router/outbound/AGENTS.md) (package `document_sync_router_outbound`) | Part of `document_sync_router`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`documents`](documents/AGENTS.md) | The documents family's entry point: re-exports `documents_core` and the optional inbound/outbound adapters, with their features. |
| [`documents/core`](documents/core/AGENTS.md) (package `documents_core`) | Part of `documents`: the domain: models, ports and services. No I/O. |
| [`documents/inbound`](documents/inbound/AGENTS.md) (package `documents_inbound`) | Part of `documents`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`documents/outbound`](documents/outbound/AGENTS.md) (package `documents_outbound`) | Part of `documents`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| `lexical_mention_extractor` |  |
| [`static_file`](static_file/AGENTS.md) | Shared infrastructure for attachments and uploads — a hex crate for resolving static file (SFS) references into URLs or metadata without callers depending on … |
| [`static_file/core`](static_file/core/AGENTS.md) (package `static_file_core`) | Part of `static_file`: the domain: models, ports and services. No I/O. |
| [`static_file/inbound`](static_file/inbound/AGENTS.md) (package `static_file_inbound`) | Part of `static_file`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`static_file/outbound`](static_file/outbound/AGENTS.md) (package `static_file_outbound`) | Part of `static_file`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/documents/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
