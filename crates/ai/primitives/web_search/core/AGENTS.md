# web_search_core

The domain: models, ports and services. No I/O. Family guide: [`web_search`](../AGENTS.md).

## Map

- `models`: Web search and page fetch requests, results, and failures.
- `ports`: The seam a web search vendor plugs into.
- `service`: Web search and fetch for a user: validation, AI admission, the provider call, and usage metering.
