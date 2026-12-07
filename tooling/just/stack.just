# The local stack: xtask_local orchestration (`just run_local` stays at the
# root), Docker networks and Compose, FusionAuth, LocalStack, and the dev image
# and BuildKit caches. Recipes run from the repository root.

set working-directory := '../..'
set positional-arguments

import 'vars.just'

[default]
[private]
list:
    @just --list stack

# Lower-level stack control for Cursor Cloud and bakes. Prefer run_local, which needs no terminal.
#   just stack up                      # WIPES the instance; static frontend served by the proxy
#   just stack update                  # adopt a new build; volumes stay
#   just stack update --services contacts_service  # rebuild only these; status lists stale ones
#   just stack status --json           # machine-readable state
#   just stack down                    # reclaim everything
[doc("Bring a stack up headless; WIPES the instance first.")]
up *ARGS:
    mj --name stack -- {{ xtask }} stack up "$@"

# Adopt a new build into a running stack; volumes stay.
update *ARGS:
    mj --name stack -- {{ xtask }} stack update "$@"

# The stack's state (`--json` for machines).
status *ARGS:
    mj --name stack -- {{ xtask }} stack status "$@"

# Remove the stack's containers, volumes, and state.
down *ARGS:
    mj --name stack -- {{ xtask }} stack down "$@"

# Run local binaries against shared dev resources (no local infra).
dev *ARGS:
    {{ xtask }} run-dev "$@"

# Give every team on a running local stack its Passwords vault (teams created after startup need this).
#   just stack passwords                      # default instance
#   just stack passwords --instance agent-a
[doc("Give every team on a running local stack its Passwords vault.")]
passwords *ARGS:
    {{ xtask }} passwords-provision "$@"

# Check tools/toolchain/ports/env for the local stack.
doctor *ARGS:
    {{ xtask }} doctor-local "$@"

# Show an instance's endpoints and container states without starting anything.
status-local *ARGS:
    @{{ xtask }} status-local "$@"

# Reset (drop, recreate, migrate) the instance database.
reset *ARGS:
    {{ xtask }} reset-local "$@"

# Remove an instance's containers, networks, and volumes.
destroy *ARGS:
    {{ xtask }} destroy-local "$@"

# Stop an instance's containers, keeping volumes (xtask).
stop *ARGS:
    {{ xtask }} stop-local "$@"

# Creates global networks that are shared across docker-compose files
networks:
    docker network create databases 2>/dev/null || true -- db network
    docker network create auth 2>/dev/null || true -- fusionauth network
    docker volume create macro_postgres_data 2>/dev/null || true
    docker volume create macro_redis_data 2>/dev/null || true
    docker volume create macro_opensearch_data 2>/dev/null || true
    docker volume create macro_kafka_data 2>/dev/null || true
    docker volume create fusionauth_db_data 2>/dev/null || true
    docker volume create fusionauth_config 2>/dev/null || true
    echo "docker networks and volumes created"

# Write the local Doppler config (`<CONFIG>_personal`) to .env.
env CONFIG="lcl":
    #!/usr/bin/env bash
    set -euo pipefail
    DOPPLER_CONFIG={{ quote(CONFIG + "_personal") }}
    # Use JSON + jq so multiline secrets become single dotenv entries with escaped newlines.
    doppler secrets download --project local --config "$DOPPLER_CONFIG" --format json --no-file \
      | jq -r '
        def trim_surrounding_newlines:
          sub("^[\r\n]+"; "") | sub("[\r\n]+$"; "");
        to_entries
          | sort_by(.key)[]
          | "\(.key)=\(.value | tostring | trim_surrounding_newlines | @json)"
      ' > .env

# Patches .env with local FusionAuth values if the Pulumi stack exists.
# Requires FusionAuth to be running — starts it temporarily if needed.
[doc("Patch .env with local FusionAuth values if the Pulumi stack exists.")]
fusionauth-env:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -f .env ]; then
      echo "Error: .env not found. Run 'just stack env' first."
      exit 1
    fi
    if ! pulumi stack output macroApplicationClientId -s local -C infra/stacks/fusionauth-instance &>/dev/null; then
      echo "Warning: Pulumi local stack not found — skipping FusionAuth env patching."
      echo "         Run 'just setup' if this is a fresh checkout."
      exit 0
    fi
    if [ ! -f infra/stacks/fusionauth-instance/.env ]; then
      echo "FusionAuth docker env not found; downloading it..."
      just infra/stacks/fusionauth-instance/get_fusionauth_env
    fi
    # FusionAuth must be running to read the client secret
    NEEDS_STOP=false
    cleanup() {
      if [ "$NEEDS_STOP" = true ]; then
        echo "Stopping temporary FusionAuth..."
        {{ compose }} stop fusionauth
      fi
    }
    trap cleanup EXIT

    if ! curl -s http://localhost:9011/api/status 2>/dev/null | grep -q '"Ok"'; then
      echo "Starting FusionAuth temporarily to read config..."
      NEEDS_STOP=true
      {{ compose }} up fusionauth -d --wait
    fi
    just infra/stacks/fusionauth-instance/insert_local_fusionauth_variables

# Setup FusionAuth: start containers, wait for healthy, run Pulumi config
# stop container
[doc("Set up FusionAuth: start it, wait for healthy, run its Pulumi config.")]
fusionauth-setup:
    just stack networks
    just infra/stacks/fusionauth-instance/setup

# Stop FusionAuth containers
fusionauth-stop:
    docker compose -f infra/stacks/fusionauth-instance/docker-compose.yml down

# Build dev service Docker images to pre-warm the cache used by root `run_local`.
images:
    docker build -f docker/Dockerfile.dev --target services_bundle -t macro-local-rust-services:dev .
    docker build -f docker/Dockerfile.search_processing_service.dev --target search_processing_service -t macro-local-search-processing-service:dev .

# Clear all BuildKit build cache (full cold rebuild next time)
cache-clear:
    docker builder prune --all -f

# Clear only the Rust target caches (keeps downloaded crates, forces recompilation)
cache-clear-targets:
    docker builder prune --filter type=exec.cachemount --filter id=rust-target-dev-debug -f
    docker builder prune --filter type=exec.cachemount --filter id=rust-target-dev-release -f

# LocalStack: local AWS emulation.

# Start LocalStack for local AWS emulation
# Pinned to v4 — `latest` requires LOCALSTACK_AUTH_TOKEN for all features.
[doc("Start LocalStack (pinned to v4) for local AWS emulation.")]
localstack-start:
  #!/usr/bin/env bash
  set -euo pipefail
  if docker ps --format '{{ "{{.Names}}" }}' | grep -qx localstack; then
    echo "LocalStack already running"
  elif docker ps -a --format '{{ "{{.Names}}" }}' | grep -qx localstack; then
    docker start localstack >/dev/null
    echo "LocalStack started"
  else
    docker run -d --name localstack \
      --network databases \
      -p 4566:4566 \
      -e SERVICES=sqs,dynamodb,s3 \
      localstack/localstack:4
    echo "LocalStack started"
  fi
  docker network connect databases localstack 2>/dev/null || true
  echo "Waiting for LocalStack to be ready..."
  until curl -fsS http://localhost:4566/_localstack/health >/dev/null 2>&1; do sleep 1; done
  echo "LocalStack ready"

# Create SQS queues in LocalStack
localstack-queues:
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name notification-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name notification-ingress-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name push-delivery-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name webhook-event-queue.fifo --attributes FifoQueue=true || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-backfill-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-crm-cleanup-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-crm-population-queue.fifo --attributes FifoQueue=true,VisibilityTimeout=60,DelaySeconds=10 || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name delete-chat-handler-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name contacts-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name convert-service-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name delete-document-handler-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name document-upload-finalizer-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name document-text-extractor-lambda-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-scheduled-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-gmail-inbox-sync-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-gmail-inbox-retry-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-gmail-ops-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-gmail-ops-retry-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-refresh-queue --attributes VisibilityTimeout=300 || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-link-maintenance-queue --attributes VisibilityTimeout=300 || true
  aws --endpoint-url=http://localhost:4566 sqs set-queue-attributes --queue-url http://localhost:4566/000000000000/email-service-refresh-queue --attributes VisibilityTimeout=300
  aws --endpoint-url=http://localhost:4566 sqs set-queue-attributes --queue-url http://localhost:4566/000000000000/email-service-link-maintenance-queue --attributes VisibilityTimeout=300
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name search-event-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-sfs-delete-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name email-service-sfs-mapper-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name static-file-s3-event-notification-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name reminder-dispatch-queue || true
  aws --endpoint-url=http://localhost:4566 sqs create-queue --queue-name calendar-reminder-dispatch-queue || true
  @echo "SQS queues created"

# Fan out every reminder that is currently due, once.
#
# In dev and prod an EventBridge rule puts this same payload on the queue every
# minute. There is no EventBridge locally, so nothing fires until you send it —
# either once with this, or on a loop with `just stack tick-reminders`.
[doc("Fan out every reminder that is currently due, once.")]
poke-reminders:
  #!/usr/bin/env bash
  set -euo pipefail
  url=$(aws --endpoint-url=http://localhost:4566 sqs get-queue-url \
    --queue-name reminder-dispatch-queue --query QueueUrl --output text)
  aws --endpoint-url=http://localhost:4566 sqs send-message \
    --queue-url "$url" --message-body '{"operation":"sweep"}' >/dev/null
  echo "reminder sweep enqueued"

# Stand in for the EventBridge schedule: sweep once a minute until interrupted.
tick-reminders:
  #!/usr/bin/env bash
  set -euo pipefail
  echo "sweeping reminders every 60s; ctrl-c to stop"
  while true; do
    just stack poke-reminders
    sleep 60
  done

# Fan out every calendar event reminder that is currently due, once.
#
# Same EventBridge stand-in as `just stack poke-reminders`, for the calendar
# reminder dispatch queue.
[doc("Fan out every calendar event reminder that is currently due, once.")]
poke-calendar-reminders:
  #!/usr/bin/env bash
  set -euo pipefail
  url=$(aws --endpoint-url=http://localhost:4566 sqs get-queue-url \
    --queue-name calendar-reminder-dispatch-queue --query QueueUrl --output text)
  aws --endpoint-url=http://localhost:4566 sqs send-message \
    --queue-url "$url" --message-body '{"operation":"sweep"}' >/dev/null
  echo "calendar reminder sweep enqueued"

# Stand in for the EventBridge schedule: sweep once a minute until interrupted.
tick-calendar-reminders:
  #!/usr/bin/env bash
  set -euo pipefail
  echo "sweeping calendar reminders every 60s; ctrl-c to stop"
  while true; do
    just stack poke-calendar-reminders
    sleep 60
  done

# Create DynamoDB tables in LocalStack
localstack-tables:
  # bulk-upload table (PK + SK with GSI)
  aws --endpoint-url=http://localhost:4566 dynamodb create-table \
    --table-name bulk-upload \
    --attribute-definitions \
      AttributeName=PK,AttributeType=S \
      AttributeName=SK,AttributeType=S \
    --key-schema \
      AttributeName=PK,KeyType=HASH \
      AttributeName=SK,KeyType=RANGE \
    --billing-mode PAY_PER_REQUEST \
    --global-secondary-indexes '[{"IndexName":"DocumentPkIndex","KeySchema":[{"AttributeName":"SK","KeyType":"HASH"}],"Projection":{"ProjectionType":"ALL"}}]' \
    || true
  # connection-gateway table (PK + SK with GSI)
  aws --endpoint-url=http://localhost:4566 dynamodb create-table \
    --table-name connection-gateway-table \
    --attribute-definitions \
      AttributeName=PK,AttributeType=S \
      AttributeName=SK,AttributeType=S \
    --key-schema \
      AttributeName=PK,KeyType=HASH \
      AttributeName=SK,KeyType=RANGE \
    --billing-mode PAY_PER_REQUEST \
    --global-secondary-indexes '[{"IndexName":"ConnectionPkIndex","KeySchema":[{"AttributeName":"SK","KeyType":"HASH"},{"AttributeName":"PK","KeyType":"RANGE"}],"Projection":{"ProjectionType":"ALL"}}]' \
    || true
  # static-file-metadata table (simple key)
  aws --endpoint-url=http://localhost:4566 dynamodb create-table \
    --table-name static-file-metadata \
    --attribute-definitions \
      AttributeName=file_id,AttributeType=S \
    --key-schema \
      AttributeName=file_id,KeyType=HASH \
    --billing-mode PAY_PER_REQUEST \
    || true
  @echo "DynamoDB tables created"

# Create S3 buckets in LocalStack
localstack-buckets:
  aws --endpoint-url=http://localhost:4566 s3 mb s3://macro-email-attachments || true
  aws --endpoint-url=http://localhost:4566 s3 mb s3://doc-storage || true
  aws --endpoint-url=http://localhost:4566 s3 mb s3://docx-upload || true
  aws --endpoint-url=http://localhost:4566 s3 mb s3://static-file-storage || true
  aws --endpoint-url=http://localhost:4566 s3 mb s3://bulk-upload-staging || true
  aws --endpoint-url=http://localhost:4566 s3 mb s3://macro-call-recording-local || true
  aws --endpoint-url=http://localhost:4566 s3 mb s3://agent-session-changes || true
  aws --endpoint-url=http://localhost:4566 s3 mb s3://github-pull-request-patches || true
  # Apply CORS configuration to all buckets
  for bucket in macro-email-attachments doc-storage docx-upload static-file-storage bulk-upload-staging macro-call-recording-local agent-session-changes github-pull-request-patches; do \
    aws --endpoint-url=http://localhost:4566 s3api put-bucket-cors --bucket $bucket --cors-configuration '{"CORSRules":[{"AllowedOrigins":["http://localhost:3000","http://localhost:3001","http://localhost:3002","http://localhost:3003","http://localhost:3004","http://localhost:3005","http://localhost:3006","http://localhost:3007","http://localhost:3008","http://localhost:3009"],"AllowedMethods":["GET","PUT","POST","DELETE","HEAD"],"AllowedHeaders":["*"],"ExposeHeaders":["ETag"],"MaxAgeSeconds":3600}]}' || true; \
  done
  @echo "S3 buckets created"

# Wire document-storage ObjectCreated events to the local upload finalizer worker.
localstack-notifications:
  #!/usr/bin/env bash
  set -euo pipefail
  queue_url="http://localhost:4566/000000000000/document-upload-finalizer-queue"
  queue_arn="arn:aws:sqs:us-east-1:000000000000:document-upload-finalizer-queue"
  policy=$(python3 - <<'PY'
  import json
  policy = {
      "Version": "2012-10-17",
      "Statement": [{
          "Effect": "Allow",
          "Principal": "*",
          "Action": "sqs:SendMessage",
          "Resource": "arn:aws:sqs:us-east-1:000000000000:document-upload-finalizer-queue",
          "Condition": {"ArnEquals": {"aws:SourceArn": "arn:aws:s3:::doc-storage"}},
      }],
  }
  print(json.dumps({"Policy": json.dumps(policy)}))
  PY
  )
  aws --endpoint-url=http://localhost:4566 sqs set-queue-attributes \
    --queue-url "$queue_url" \
    --attributes "$policy" || true
  aws --endpoint-url=http://localhost:4566 s3api put-bucket-notification-configuration \
    --bucket doc-storage \
    --notification-configuration "{\"QueueConfigurations\":[{\"Id\":\"document-upload-finalizer\",\"QueueArn\":\"$queue_arn\",\"Events\":[\"s3:ObjectCreated:*\"]}]}"
  echo "Document upload finalizer S3 notification configured"

# Full LocalStack setup
localstack:
  just stack localstack-start
  just stack localstack-queues
  just stack localstack-tables
  just stack localstack-buckets
  just stack localstack-notifications
