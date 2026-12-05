# connect_client

A pinned copy of Macro Connect's public Rust client from its private upstream
repository, at commit `0814a61`. Macro reaches Connect only through this crate;
how Macro uses it lives in `pipedream_mcp` (`outbound/connect.rs`).

- Do not edit it here. Change it upstream, copy `src/` over again and update
  the commit above. The one local difference: trace headers are injected with
  `macro_tower_layers::inject_trace_headers` instead of `connect_platform`.
- It is a copy because CI and image builds cannot read the private repo;
  replace it with a git dependency pinned to a rev once they can.
- Check: `cargo nextest run -p connect_client`.
