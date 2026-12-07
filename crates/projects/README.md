# crates/projects

## What it is

Projects and folders: `project` (the product's projects: named groups of tasks) and its description surface, `folder` (folder organization in Drive), task deduplication, and task and project templates.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

## Crates

| Crate | What it is |
| --- | --- |
| [`folder`](folder/AGENTS.md) | Part of the Projects feature (folder organization for documents and other entities). |
| [`folder/core`](folder/core/AGENTS.md) (package `folder_core`) | Part of `folder`: the domain: models, ports and services. No I/O. |
| [`folder/inbound`](folder/inbound/AGENTS.md) (package `folder_inbound`) | Part of `folder`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`folder/outbound`](folder/outbound/AGENTS.md) (package `folder_outbound`) | Part of `folder`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`initiative_description`](initiative_description/AGENTS.md) |  |
| [`project`](project/AGENTS.md) | Belongs to tasks/project management: initiatives are a named grouping of tasks. |
| [`project/core`](project/core/AGENTS.md) (package `project_core`) | Part of `project`: the domain: models, ports and services. No I/O. |
| [`project/inbound`](project/inbound/AGENTS.md) (package `project_inbound`) | Part of `project`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`project/outbound`](project/outbound/AGENTS.md) (package `project_outbound`) | Part of `project`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`tasks/task_date_firings`](tasks/task_date_firings/AGENTS.md) | Schedules due and start date firings for tasks. |
| [`tasks/task_date_firings/core`](tasks/task_date_firings/core/AGENTS.md) (package `task_date_firings_core`) | Models, ports and services. |
| [`tasks/task_date_firings/inbound`](tasks/task_date_firings/inbound/AGENTS.md) (package `task_date_firings_inbound`) | Adapters that drive the core. |
| [`tasks/task_date_firings/outbound`](tasks/task_date_firings/outbound/AGENTS.md) (package `task_date_firings_outbound`) | Adapters that implement the core ports. |
| [`tasks/task_dedup`](tasks/task_dedup/AGENTS.md) | Part of the Projects/Tasks feature — detects duplicate tasks by embedding a task, searching a pgvector corpus, and judging candidate duplicates with an LLM. |
| [`tasks/task_dedup/cli`](tasks/task_dedup/cli/AGENTS.md) |  |
| [`tasks/task_dedup/core`](tasks/task_dedup/core/AGENTS.md) (package `task_dedup_core`) | Part of `task_dedup`: the domain: models, ports and services. No I/O. |
| [`tasks/task_dedup/outbound`](tasks/task_dedup/outbound/AGENTS.md) (package `task_dedup_outbound`) | Part of `task_dedup`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`templates/entity_templates`](templates/entity_templates/AGENTS.md) | Shared template policy for task and project templates: ownership, revisions, calendar dates and field configuration. |
| [`templates/project_templates`](templates/project_templates/AGENTS.md) | Project templates: capture, replay-safe application and primary PostgreSQL persistence. |
| [`templates/project_templates/core`](templates/project_templates/core/AGENTS.md) (package `project_templates_core`) | Part of `project_templates`: the domain: models, ports and services. No I/O. |
| [`templates/project_templates/outbound`](templates/project_templates/outbound/AGENTS.md) (package `project_templates_outbound`) | Part of `project_templates`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`templates/task_templates`](templates/task_templates/AGENTS.md) | Personal and team task configurations with current membership authorization and replay-safe writes. |
| [`templates/task_templates/core`](templates/task_templates/core/AGENTS.md) (package `task_templates_core`) | Part of `task_templates`: the domain: models, ports and services. No I/O. |
| [`templates/task_templates/outbound`](templates/task_templates/outbound/AGENTS.md) (package `task_templates_outbound`) | Part of `task_templates`: the outbound adapters behind the core's ports: storage, queues and external clients. |
| [`time_tracking`](time_tracking/AGENTS.md) | Task timers, logged time and reports. |
| [`time_tracking/core`](time_tracking/core/AGENTS.md) (package `time_tracking_core`) | Part of `time_tracking`: the domain: models, ports and services. No I/O. |
| [`time_tracking/inbound`](time_tracking/inbound/AGENTS.md) (package `time_tracking_inbound`) | Part of `time_tracking`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. |
| [`time_tracking/outbound`](time_tracking/outbound/AGENTS.md) (package `time_tracking_outbound`) | Part of `time_tracking`: the outbound adapters behind the core's ports: storage, queues and external clients. |

## Recipes

- Add a crate here: create `crates/projects/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members` and run
  `cargo x deps`, which adds its `[workspace.dependencies]` entry once
  something depends on it. Add it to the table above.
