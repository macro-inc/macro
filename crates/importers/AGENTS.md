# crates/importers

Importers that bring work from other tools into Macro through the user's
connected apps (`crates/integrations/connectors`): the shared import pipeline (`import`), its provider
importers (Asana, Attio, ClickUp, Google Drive, HubSpot, Jira, Linear, Notion)
and the import tracker.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`import`](import/AGENTS.md), [`import_asana`](import_asana/AGENTS.md), [`import_attio`](import_attio/AGENTS.md), [`import_clickup`](import_clickup/AGENTS.md), [`import_drive`](import_drive/AGENTS.md), [`import_hubspot`](import_hubspot/AGENTS.md), [`import_jira`](import_jira/AGENTS.md), [`import_linear`](import_linear/AGENTS.md), [`import_notion`](import_notion/AGENTS.md), [`import_tracker`](import_tracker/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate, and this group's notes, are in [README.md](README.md).
