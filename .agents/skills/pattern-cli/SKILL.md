---
name: pattern-cli
description: Build or port a Rust CLI with typed clap arguments, explicit operator targets, stable output, and hexagonal layout.
---

# Rust CLI pattern

- Derive clap `Parser`, `Subcommand` and `ValueEnum`. Match closed choices exhaustively. Parse domain IDs, URLs and paths at the boundary. Forward child argv as OS strings.
- Require `--env <dev|prod>` for production-capable operator commands. Resolve the typed target with `default_for_environment(env)` or `new_for_environment(env)`. Avoid `XServiceUrl::new()` because it can fall back to prod. Require confirmation or `--yes` for destructive actions and production writes.
- Send results to stdout. Send prompts, progress and tracing to stderr. Offer `--json` for scripted results and preserve existing protocol output.
- Export telemetry with the repo's OpenTelemetry layers or `opentelemetry-otlp`. Configure a CLI's tracing subscriber to write to stderr. Get the collector endpoint from typed config. Never encode OTLP by hand or hardcode the collector host.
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

The [`teammates_admin brain-migrations` subcommand](../../../tooling/teammates_admin/src/brain_migrations.rs)
reuses the operator CLI's explicit `--env` selection and typed exit codes.

```rust
use std::path::PathBuf;
use agent_git_core::migrations::MigrationNumber;
use clap::Subcommand;
use macro_user_id::user_id::MacroUserIdStr;

#[derive(Subcommand)]
enum BrainMigrationCommand {
    Status {
        #[arg(value_parser = parse_agent)]
        agent: MacroUserIdStr<'static>,
        #[arg(long)]
        internal_api_key_file: PathBuf,
    },
    Unanswered {
        number: MigrationNumber,
        #[arg(long, default_value_t = 100)]
        limit: u32,
        #[arg(long)]
        internal_api_key_file: PathBuf,
    },
}
```

Follow the [CLI recipe](../../../docs/development/cli.md) for config, confirmation and output contracts.
