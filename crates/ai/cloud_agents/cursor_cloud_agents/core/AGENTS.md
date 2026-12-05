# cursor_cloud_agents_core

The domain: models, ports and services. No I/O. Family guide: [`cursor_cloud_agents`](../AGENTS.md).

## Map

- `artifact`: Walkthrough artifacts and the markdown that presents them.
- `error`: Errors the domain can produce.
- `event`: The Cursor cloud event vocabulary the translation consumes.
- `inline_image`: The `<img>` tags Cursor streams for sandbox files, and dropping them.
- `model`: Identifiers and small value types.
- `model_options`: Cursor model catalog expressed as ACP configuration.
- `slash_commands`: Slash commands advertised over ACP (`available_commands_update`).
- `ports`: The capabilities the domain requires from the outside.
- `prompt_image`: Pasted links resolved into Cursor prompt images.
- `service`: The session service: prompts in, translated updates out.
- `translate`: The pure Cursor→ACP translation machine.
- `journal`: Durable native inputs and their complete replay machine.
- `memory_journal`: Process-local journal for standalone agents and tests.
- `replay`: Replaying recorded raw SSE back through decode → translate.
