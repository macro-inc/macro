# suggestions_core

The domain: models, ports and services. No I/O. Family guide: [`suggestions`](../AGENTS.md).

## Map

- `check`: Checking what a generation session writes, before it is stored.
- `lifecycle`: A suggestion's lifecycle: which `SuggestionState` each thing done to a suggestion moves it from, and to.
- `model`: What a suggestion is, as stored, served to the person and written by generation sessions.
- `ports`: What suggestions need from outside, and the API they serve.
- `prompt`: What a suggestions session of a generation is told.
- `resolution`: Ending suggestions by events between generation runs: the one place code changes a suggestion's state on its o…
- `run`: A background run's state machine: where a run of a background prompt suggestion is, and how each thing that ha…
- `service`: The suggestions service: the person's feed, which they and their own agent read and act on, and the tools hidd…
- `topic`: Topics: what suggestions are grouped under in For you.
