# agent_code_mode_core

The domain: models, ports and services. No I/O. Family guide: [`agent_code_mode`](../AGENTS.md).

## Map

- `reviews`: Persistent session interactions; completing an execution never closes a review.
- `connected_apps`: A running execution's route to the session agent's connected apps.
- `teammate_apps`: An agent teammate's own connected apps, outside any session.
- `ui_commands`: A running program showing the person who prompted its turn something in the Macro app tab they typed in (`macr…
