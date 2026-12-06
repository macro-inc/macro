# hosted_runtimes_cli

Command-line entry points that compose the hosted runtimes family layers. Family guide: [`hosted_runtimes`](../AGENTS.md).

## Start here

- `Cargo.toml` lists the declared binary names.
- `src/` contains the entry points and their command arguments.

## Boundaries

Keep domain behavior in the core crate and I/O in the adapter crates.

## Checks

- `cargo check -p hosted_runtimes_cli --all-targets`
