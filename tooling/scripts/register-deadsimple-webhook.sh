#!/usr/bin/env bash
# Register the account-wide deadsimple.email webhook that wakes agent
# teammates when mail arrives, for one environment; part of setting it up.
# A new webhook's signing secret is printed once: put it in Doppler
# email-service <env> as DEADSIMPLE_WEBHOOK_SECRET. Running it again reports
# the webhook, and turns its deliveries back on if the provider turned them
# off after failures in a row.
#
#   tooling/scripts/register-deadsimple-webhook.sh dev
set -euo pipefail

case "${1:-}" in
  dev) doppler_config=dev ;;
  prod) doppler_config=prd ;;
  *)
    echo "usage: $0 <dev|prod>" >&2
    exit 2
    ;;
esac

cd "$(git rev-parse --show-toplevel)"
# The query cache is checked in, so no database is needed to build.
doppler run --project email-service --config "$doppler_config" -- \
  env SQLX_OFFLINE=true cargo run --quiet -p agent_mailbox --features register-webhook \
  --bin register_deadsimple_webhook -- --environment "$1"
