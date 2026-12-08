#!/usr/bin/env bash
# Register the account-wide deadsimple.email webhook for an environment.
# Save the one-time signing secret from stdout in that environment's Doppler
# email-service config as DEADSIMPLE_WEBHOOK_SECRET.
set -euo pipefail

case "${1:-}" in
  dev|prod) environment="$1"; shift ;;
  *)
    echo "usage: $0 <dev|prod> [--yes] [--json]" >&2
    exit 2
    ;;
esac

cd "$(git rev-parse --show-toplevel)"
# The query cache is checked in, so no database is needed to build.
export SQLX_OFFLINE=true
exec cargo run --quiet -p agent_mailbox_cli \
  --bin register_deadsimple_webhook -- --env "$environment" "$@"
