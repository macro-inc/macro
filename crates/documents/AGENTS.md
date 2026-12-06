# crates/documents

Role model for `pattern-ai-tool`; keep it exemplary, change the skill when you change the shape.

Documents: the document domain (blocks, uploads, conversions, sharing), collaborative surfaces, the native sync service domain (`document_sync`) and its router, static files, and Lexical mention extraction. The Cloudflare sync worker itself stays in `services/sync_service`.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`collab_surface`](collab_surface/AGENTS.md), [`document_sync`](document_sync/AGENTS.md), [`document_sync_router`](document_sync_router/AGENTS.md), [`documents`](documents/AGENTS.md), [`static_file`](static_file/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
