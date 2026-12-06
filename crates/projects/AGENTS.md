# crates/projects

Projects and folders: `project` (the product's projects: named groups of tasks) and its description surface, `folder` (folder organization in Drive), task deduplication, and task and project templates.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`folder`](folder/AGENTS.md), [`initiative_description`](initiative_description/AGENTS.md), [`project`](project/AGENTS.md), [`tasks/task_date_firings`](tasks/task_date_firings/AGENTS.md), [`tasks/task_dedup`](tasks/task_dedup/AGENTS.md), [`templates/entity_templates`](templates/entity_templates/AGENTS.md), [`templates/project_templates`](templates/project_templates/AGENTS.md), [`templates/task_templates`](templates/task_templates/AGENTS.md), [`time_tracking`](time_tracking/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
