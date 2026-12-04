# crates/projects

Projects and folders: `project` (the product's projects: named groups of tasks) and its description surface, `folder` (folder organization in Drive), task deduplication, and task and project templates.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`task_templates`](task_templates/AGENTS.md), [`entity_templates`](entity_templates/AGENTS.md), [`project_templates`](project_templates/AGENTS.md), [`folder`](folder/AGENTS.md), [`time_tracking`](time_tracking/AGENTS.md), [`project`](project/AGENTS.md), [`task_dedup`](task_dedup/AGENTS.md), [`task_date_firings`](task_date_firings/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
