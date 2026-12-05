# universal_input_core

The domain: models, ports and services. No I/O. Family guide: [`universal_input`](../AGENTS.md).

## Map

- `test_spans`: Span capture for this family's tests.
- `search`: Select a search type before extracting only the filters supported by that type.
- `temporal`: Model-selected temporal expressions resolved against the caller's clock in Rust.
- `telemetry`: Build-time prompt and recipe versions and extraction-failure telemetry shared with the adapters.
