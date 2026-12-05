# crates/projects

## What it is

Projects and folders: `project` (the product's projects: named groups of tasks) and its description surface, `folder` (folder organization in Drive), task deduplication, and task and project templates.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`task_templates`](task_templates/AGENTS.md) | Personal and team task configurations with current membership authorization and replay-safe writes. |
| [`task_templates/core`](task_templates/core/AGENTS.md) (package `task_templates_core`) | Part of `task_templates`: the domain: models, ports and services. No I/O. |
| [`task_templates/outbound`](task_templates/outbound/AGENTS.md) (package `task_templates_outbound`) | Part of `task_templates`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`entity_templates`](entity_templates/AGENTS.md) | Shared template policy for task and project templates: ownership, revisions, calendar dates and field configuration. |
| [`project_templates`](project_templates/AGENTS.md) | Project templates: capture, replay-safe application and primary PostgreSQL persistence. |
| [`project_templates/core`](project_templates/core/AGENTS.md) (package `project_templates_core`) | Part of `project_templates`: the domain: models, ports and services. No I/O. |
| [`project_templates/outbound`](project_templates/outbound/AGENTS.md) (package `project_templates_outbound`) | Part of `project_templates`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`folder`](folder/AGENTS.md) | Part of the Projects feature (folder organization for documents and other entities). |
| [`folder/core`](folder/core/AGENTS.md) (package `folder_core`) | Part of `folder`: the domain: models, ports and services. No I/O. |
| [`folder/inbound`](folder/inbound/AGENTS.md) (package `folder_inbound`) | Part of `folder`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`folder/outbound`](folder/outbound/AGENTS.md) (package `folder_outbound`) | Part of `folder`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`time_tracking`](time_tracking/AGENTS.md) | Task timers, logged time and reports. |
| [`time_tracking/core`](time_tracking/core/AGENTS.md) (package `time_tracking_core`) | Part of `time_tracking`: the domain: models, ports and services. No I/O. |
| [`time_tracking/inbound`](time_tracking/inbound/AGENTS.md) (package `time_tracking_inbound`) | Part of `time_tracking`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`time_tracking/outbound`](time_tracking/outbound/AGENTS.md) (package `time_tracking_outbound`) | Part of `time_tracking`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| `initiative_description` |  |
| [`project`](project/AGENTS.md) | Belongs to tasks/project management: initiatives are a named grouping of tasks. |
| [`project/core`](project/core/AGENTS.md) (package `project_core`) | Part of `project`: the domain: models, ports and services. No I/O. |
| [`project/inbound`](project/inbound/AGENTS.md) (package `project_inbound`) | Part of `project`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`project/outbound`](project/outbound/AGENTS.md) (package `project_outbound`) | Part of `project`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`task_dedup`](task_dedup/AGENTS.md) | Part of the Projects/Tasks feature — detects duplicate tasks by embedding a task, searching a pgvector corpus, and judging candidate duplicates with an LLM. |
| [`task_dedup/core`](task_dedup/core/AGENTS.md) (package `task_dedup_core`) | Part of `task_dedup`: the domain: models, ports and services. No I/O. |
| [`task_dedup/outbound`](task_dedup/outbound/AGENTS.md) (package `task_dedup_outbound`) | Part of `task_dedup`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`task_date_firings`](task_date_firings/AGENTS.md) | Schedules due and start date firings for tasks. |
| [`task_date_firings/core`](task_date_firings/core/AGENTS.md) (package `task_date_firings_core`) | Models, ports and services. |
| [`task_date_firings/inbound`](task_date_firings/inbound/AGENTS.md) (package `task_date_firings_inbound`) | Adapters that drive the core. |
| [`task_date_firings/outbound`](task_date_firings/outbound/AGENTS.md) (package `task_date_firings_outbound`) | Adapters that implement the core ports. |

## Recipes

- Add a crate here: create `crates/projects/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
