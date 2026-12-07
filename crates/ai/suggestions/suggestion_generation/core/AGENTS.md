# suggestion_generation_core

The domain: models, ports and services. No I/O. Family guide: [`suggestion_generation`](../AGENTS.md).

## Map

- `audience`: Who counts in for nightly generations from the suggestions feed: like an app load, only paid plans, with their…
- `cadence`: How often routine suggestions come: a generation includes a routines session at onboarding, then once a week,…
- `generation`: A generation's lifecycle: its status, the events that end it, whether a new one may start, and what the person…
- `model`: What a generation is: a run of hidden sessions for one person.
- `night`: When a person's nightly generation is due: once a night, at a time of their own inside `NIGHT` in their zone…
- `nightly`: What the nightly tick does with each person due a run, and when they are due next.
- `ports`: What generations need from storage and the harness.
- `service`: Generations: runs of hidden agent sessions that write a person's suggestions and routine suggestions.
- `session`: A generation session's lifecycle: how its turn ends, and how far its cleanup got.
