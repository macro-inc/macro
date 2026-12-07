set positional-arguments

# Freeze Docker Compose resources across checkouts/worktrees. Local setup is
# single-instance by design; do not derive resource names from the directory.
# Exports here reach every module's recipes too.
export COMPOSE_PROJECT_NAME := "macro"
export AWS_PAGER := ""

import 'tooling/just/vars.just'
import 'tooling/just/check.just'
import 'tooling/just/checks.just'

# Recipes are grouped into modules: `just <module> <recipe>`, e.g.
# `just rust clippy`, `just stack status --json`, `just web build-wasm`.
# `just --list --list-submodules` lists every recipe.
mod rust 'tooling/just/rust.just'
mod db 'tooling/just/db.just'
mod stack 'tooling/just/stack.just'
mod e2e 'tooling/just/e2e.just'
mod lambda 'tooling/just/lambda.just'
mod deploy 'tooling/just/deploy.just'
mod nix 'tooling/just/nix.just'
mod pptx 'tooling/just/pptx.just'
mod ensure 'tooling/just/ensure.just'
mod web 'apps/web'
mod desktop 'apps/web/tauri/src-tauri'
mod sdk 'packages/sdk'
mod seed 'tooling/seed_cli'

# Short name for the fully local development stack.
alias local := run_local

# Start a fully local stack (xtask: native build + runtime image + infra + proxy + frontend).
#   just run_local                      # default instance
#   just run_local --instance agent-a   # isolated, concurrent instance
#   just run_local --no-doppler --env-file ./local.env --no-frontend --no-build
#   just run_local --no-snapshot        # re-run the full DB/kickstart/index init
#   just run_local --detach             # background, returns once ready (automatic with no terminal)
#   just run_local status --json        # also: wait, logs, rebuild, restart-frontend, stop
[doc("Start a fully local stack (`--instance <name>` for an isolated one).")]
run_local *ARGS:
    mj --name run-local -- {{ xtask }} run-local "$@"

# Apply a seed scenario (teams/perms/entities) to the local stack, e.g.
# `just seed-scenario apply --file seed/scenarios/team-perms.json`.
# Add --force to drop and re-migrate the local database first (pristine world).
# `just seed-scenario status` reports what's applied and re-prints login links.
# Pass `--instance <name>` before the scenario subcommand to target a named
# `run_local` stack. Omitting it targets the default `macro` instance.
[doc("Apply a seed scenario to the local stack (`apply --file …`, `status`).")]
seed-scenario *ARGS:
    @{{ xtask }} seed-scenario "$@"

# Test one package. There is no whole-workspace test: name a Cargo package, a
# crate directory, or a path in a JavaScript package (apps/web, packages/*).
# Arguments after the target go to `cargo test` or the package's `test` script.
#   just test soup_core                  # cargo test -p soup_core
#   just test tooling/mj                 # the crate in that directory
#   just test apps/web src/lib/foo.test.ts
[doc("Test one package: a Cargo package, a crate directory, or a JS package path.")]
test *ARGS:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$#" -eq 0 ]; then
      echo "usage: just test <cargo-package | crate-dir | js-package-path> [args...]" >&2
      echo "There is no whole-workspace test; name one package." >&2
      exit 2
    fi
    root={{ quote(justfile_directory()) }}
    target="$1"; shift
    \cd {{ quote(invocation_directory()) }}
    if [ ! -e "$target" ]; then
      \cd "$root"
      exec just rust test "$target" "$@"
    fi
    path=$(realpath "$target")
    case "$path" in
      "$root"/*) ;;
      *) echo "just test: $target is not inside the repository" >&2; exit 2 ;;
    esac
    dir=$path
    [ -d "$dir" ] || dir=$(dirname "$dir")
    while [ "$dir" != "$root" ]; do
      if [ -f "$dir/Cargo.toml" ] && grep -q '^\[package\]' "$dir/Cargo.toml"; then
        # --manifest-path also covers crates with their own workspace
        # (tooling/mj, apps/web/tauri), which `-p` from the root can't name.
        \cd "$dir"
        exec mj --name rust-test -- cargo test --manifest-path "$dir/Cargo.toml" "$@"
      fi
      if [ -f "$dir/package.json" ]; then
        if ! grep -q '"test" *:' "$dir/package.json"; then
          echo "just test: $dir/package.json has no test script" >&2
          exit 2
        fi
        rel=${path#"$dir"}
        rel=${rel#/}
        \cd "$dir"
        if [ -n "$rel" ]; then set -- "$rel" "$@"; fi
        exec mj --name js-test -- bun run test "$@"
      fi
      dir=$(dirname "$dir")
    done
    echo "just test: no Cargo package or JavaScript package contains $target; there is no whole-workspace test" >&2
    exit 2

[doc("One-time local setup: env, networks, LocalStack, databases, FusionAuth, images.")]
setup:
    just stack env
    just stack networks
    just stack localstack
    just db setup-local
    just infra/stacks/fusionauth-instance/setup
    just stack images
    @echo "Setup complete."

[doc("Tear down FusionAuth and the Compose stack, volumes included.")]
destroy:
    just infra/stacks/fusionauth-instance/destroy
    {{ compose }} down -v

# Old names, kept for one release; use the module recipe each points to.
[private]
alias rust-check := rust::workspace-check
[private]
alias clippy := rust::clippy
[private]
alias format := rust::fmt
[private]
alias prepare_db := rust::prepare-db
[private]
alias hakari := rust::hakari
[private]
alias build := rust::build
[private]
alias clean := rust::clean
[private]
alias run_dbs := db::up
[private]
alias setup_local_dbs := db::setup-local
[private]
alias setup_macrodb := db::setup-macrodb
[private]
alias initialize_dbs := db::init
[private]
alias setup_test_envs := db::test-envs
[private]
alias setup_test_template := db::test-template
[private]
alias run_dev := stack::dev
[private]
alias status_local := stack::status-local
[private]
alias stop_local := stack::stop
[private]
alias reset_local := stack::reset
[private]
alias destroy_local := stack::destroy
[private]
alias doctor-local := stack::doctor
[private]
alias passwords_provision := stack::passwords
[private]
alias create_networks := stack::networks
[private]
alias get_environment := stack::env
[private]
alias patch_local_fusionauth_env := stack::fusionauth-env
[private]
alias setup_fusionauth := stack::fusionauth-setup
[private]
alias stop_fusionauth := stack::fusionauth-stop
[private]
alias build_dev_service_images := stack::images
[private]
alias docker_cache_clear := stack::cache-clear
[private]
alias docker_cache_clear_targets := stack::cache-clear-targets
[private]
alias setup_localstack := stack::localstack
[private]
alias start_localstack := stack::localstack-start
[private]
alias create_local_queues := stack::localstack-queues
[private]
alias create_local_tables := stack::localstack-tables
[private]
alias create_local_buckets := stack::localstack-buckets
[private]
alias configure_document_upload_finalizer_notifications := stack::localstack-notifications
[private]
alias poke_reminder_sweep := stack::poke-reminders
[private]
alias tick_reminder_sweeps := stack::tick-reminders
[private]
alias poke_calendar_reminder_sweep := stack::poke-calendar-reminders
[private]
alias tick_calendar_reminder_sweeps := stack::tick-calendar-reminders
[private]
alias email-e2e := e2e::email
[private]
alias email-e2e-coverage := e2e::email-coverage
[private]
alias email-e2e-browser := e2e::email-browser
[private]
alias email-e2e-full-stack := e2e::email-full-stack
[private]
alias imap-e2e-browser := e2e::imap-browser
[private]
alias connectors-e2e := e2e::connectors
[private]
alias local-e2e := e2e::local
[private]
alias local-e2e-rust := e2e::local-rust
[private]
alias local-e2e-ui := e2e::local-ui
[private]
alias test-email-rendering := e2e::email-rendering
[private]
alias test-email-rendering-update := e2e::email-rendering-update
[private]
alias build_lambdas := lambda::build-all
[private]
alias update-node-modules-hash := nix::node-modules-hash
[private]
alias check-node-modules-nix := nix::node-modules-check
[private]
alias pptx-cli := pptx::cli
[private]
alias pptx-refs := pptx::refs
[private]
alias pptx-score := pptx::score
[private]
alias pptx-roundtrip := pptx::roundtrip
[private]
alias pptx-loop := pptx::loop
