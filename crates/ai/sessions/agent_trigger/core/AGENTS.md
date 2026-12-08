# agent_trigger_core

The domain: models, ports and services. No I/O. Family guide: [`agent_trigger`](../AGENTS.md).

## Map

- `broker_events`: Signals published to `MacroAgentSessionsTopic`.
- `context`: Reading why an agent was called, for the trigger events that call it.
- `conversations`: Routing for a channel where an agent persona converses: messages there are turns for it, with no mention neede…
- `fanout`: Fan-out guards for agent teammates: which session an agent acted from when its action starts another agent's s…
- `processing`: Shared committed-post processing for agent trigger consumers.
- `project_assignment`: Inherit project agents when a task enters a project.
- `service`: Orchestration for evaluating one posted message.
- `sources`: The committed-post events a trigger consumer reads, and how each becomes the one shape the trigger evaluates.
- `task_assignment`: Start work for newly assigned agents in a task's discussion.
- `thread_window`: Thread context around the points where an agent was addressed.
- `yield_event`: What one incoming message means for one bot.
