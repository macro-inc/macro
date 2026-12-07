---
name: pattern-cli
description: Build or port a Rust CLI with typed clap arguments, explicit operator targets, stable output, and hexagonal layout.
---

# Rust CLI pattern

- Derive clap `Parser`, `Subcommand` and `ValueEnum`. Match closed choices exhaustively. Parse domain IDs, URLs and paths at the boundary. Forward child argv as OS strings.
- Require `--env <dev|prod>` for production-capable operator commands. Resolve the target from typed config before connecting. Require confirmation or `--yes` for destructive actions and production writes.
- Send results to stdout. Send prompts, progress and tracing to stderr. Offer `--json` for scripted results and preserve existing protocol output.
- Export telemetry through the repo's tracing and OpenTelemetry setup (`macro_entrypoint` or the shared telemetry crate). Use `opentelemetry-otlp` in standalone crates that cannot depend on it. Get the collector endpoint from typed config. Never encode OTLP by hand or hardcode the collector host.
- Map a small outcome enum to `ExitCode`. Keep clap's help and error codes and preserve child exit status for wrappers.
- Test `Cli::command().debug_assert()` and representative `try_parse_from` cases.

```text
family/                     standalone-tool/src/
  core/                     ├── main.rs    composition
  inbound/                  ├── inbound/   grammar, dispatch, rendering
  outbound/                 ├── core/      pure logic and ports
  cli/                      └── outbound/  I/O adapters
    src/bin/<name>/main.rs
    src/bin/<name>/inbound.rs
```

```rust
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
struct Cli {
    #[arg(long, value_enum)]
    env: Env,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum Env {
    Dev,
    Prod,
}

#[derive(Subcommand)]
enum Command {
    Inspect { key_file: PathBuf },
}
```

Follow the [CLI recipe](../../../docs/development/cli.md) for config, confirmation and output contracts.
