# Rust CLI development

Use standard clap derive for command-line tools. The [pattern skill](../../.agents/skills/pattern-cli/SKILL.md) summarizes the rules. The [`teammates_admin brain-migrations` subcommand](../../tooling/teammates_admin/src/brain_migrations.rs) demonstrates explicit environment selection, typed arguments and stable read output.

## Place the code

Put a domain-owned command in its family's `cli/` crate with package name `<family>_cli`. The binary is a composition root. It parses arguments, loads configuration, wires the outbound adapters and converts the final outcome to a process status. Keep command definitions, dispatch, prompts and terminal rendering in a CLI inbound module. Reuse the family's core types and logic, and the family's outbound adapters for service, filesystem, database and process I/O.

For a standalone tool, use the same boundaries as modules in one crate. Keep `main.rs` thin, put clap and rendering under `inbound/`, pure types, ports, parsers and report logic under `core/`, and process, file, network and telemetry adapters under `outbound/`. Core works on inputs and ports and performs no direct I/O.

## Define the command line

Derive `Parser` for the entry point, `Subcommand` for verbs and `ValueEnum` for closed options. Use `Args` to group options that belong together. Dispatch with exhaustive matches. Reuse existing types for IDs and URLs through `FromStr` or a clap value parser. Use `PathBuf` for paths, `OsString` for local child argv, and `String` for free text.

Require an explicit `--env <dev|prod>` for production-capable operator commands. Expose `local` only when the command can select local resources. For a local-only or dev-only operator command, keep the target set restricted. Map the CLI enum into `macro_env::Environment` once.

## Resolve the target and confirm writes

Use the [configuration and service URL rule](../../.agents/rules/config-and-service-urls.md). Load configuration once. For a stable Macro endpoint, select it through a typed `service_urls` constructor. `new()` can silently choose production. `new_for_environment(env)` still honors the sanctioned override, so validate it when an override may cross environments. Use `default_for_environment(env)` for commands that target the selected deployment's fixed endpoint.

Resolve credentials from the selected environment's scoped config. For a caller-supplied credential file, document the expected scope and authenticate against the chosen endpoint. For a direct database or endpoint input, bind or verify its environment before connecting. Avoid ad hoc config fallbacks and never print credentials.

For a destructive operation or production write, show the action and resolved target on stderr and request affirmative confirmation. Provide `--yes` for automation. A non-interactive invocation without approval, an EOF or a refusal ends before the change. When a command supports a dry run, keep `--execute` as the switch that chooses the write path. Place the root `--env` option before the subcommand. Pass both `--execute` and `--yes` for an unattended write, or omit both to preview a command that defaults to a dry run.

## Render results and return an exit status

Write result data to stdout, and direct diagnostics, progress and prompts to stderr. Configure the tracing subscriber with `with_writer(std::io::stderr)`. Add `--json` for script-facing results and serialize a documented result type with serde. A finite result should produce one JSON document followed by a newline. Preserve any existing JSONL, one-ID-per-line or stdio protocol contract. Process wrappers preserve the child's stdout, stderr and status.

Map a small outcome enum to `std::process::ExitCode`. Use 0 for success and 1 for operational failure, and let clap render argument errors and help with its normal status. Document a distinct refusal or partial failure code if scripts need one. For process wrappers, map wrapper failures separately from a forwarded child status.

## Export telemetry

Build a CLI tracing subscriber with `with_writer(std::io::stderr)`, as in [the Cursor Cloud CLI](../../crates/ai/cloud_agents/cursor_cloud_agents/cli/src/bin/cursor_cloud_agents.rs). The current `MacroEntrypoint::init()` sends dev and prod logs to stdout. Reuse the repo's OpenTelemetry layers where available, or use the standard `opentelemetry-otlp` exporter. Let the exporter encode and transport telemetry and load its collector endpoint from typed runtime config.

## Verify behavior

Use `Cli::command().debug_assert()` to validate the grammar. Use `try_parse_from` for valid invocations and cases such as unsupported modes, missing targets, malformed IDs and conflicting flags. Test confirmation and target resolution with fake ports or local fixtures. For scripted commands test stdout framing, stderr and status separately. Run the affected package's tests without targeting a live deployment.
