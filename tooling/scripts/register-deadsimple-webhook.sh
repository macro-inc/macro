#!/usr/bin/env bash
# Manage the account-wide deadsimple.email webhook that wakes agent teammates
# when mail arrives, for one environment:
#
#   register    create it inactive and print its signing secret once; put the
#               secret in Doppler email-service <env> as DEADSIMPLE_WEBHOOK_SECRET
#   activate    once email_service with the webhook route is deployed there
#   deactivate  stop deliveries
#
#   tooling/scripts/register-deadsimple-webhook.sh dev register
#   tooling/scripts/register-deadsimple-webhook.sh prod activate
set -euo pipefail

case "${1:-}" in
  dev) doppler_config=dev ;;
  prod) doppler_config=prd ;;
  *)
    echo "usage: $0 <dev|prod> <register|activate|deactivate>" >&2
    exit 2
    ;;
esac

cd "$(git rev-parse --show-toplevel)"
# The query cache is checked in, so no database is needed to build.
doppler run --project email-service --config "$doppler_config" -- \
  env SQLX_OFFLINE=true cargo run --quiet -p agent_mailbox --features register-webhook \
  --bin register_deadsimple_webhook -- --environment "$1" "${2:?register, activate or deactivate}"
