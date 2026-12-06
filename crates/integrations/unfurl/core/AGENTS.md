# unfurl_core

The domain: models, ports and services. No I/O. Family guide: [`unfurl`](../AGENTS.md).

## Map

- `favicon`: Favicon helpers used to fill in a default favicon when meta-tag extraction didn't produce one.
- `models`: Domain models for the unfurl crate.
- `url_parsers`: Custom URL parsers for services that embed document titles in their URLs rather than in their HTML metadata, a…
- `ports`: Inbound and outbound ports for the unfurl domain.
- `service`: Service implementation that drives the `UnfurlFetcher` port and turns its raw meta-tag output into a [`GetUn…
