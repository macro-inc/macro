#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(\cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
\cd "$ROOT_DIR"

export DATABASE_URL="${DATABASE_URL:-postgres://user:password@localhost:5432/macrodb}"
unset SQLX_OFFLINE

raw_owner_writes="$(rg -n --glob '!**/test.rs' --glob '!**/tests.rs' \
  'insert_entity_access_row|insert_entity\(|INSERT INTO entity_access|INSERT INTO entity ' \
  crates/documents/documents/{core,inbound,outbound}/src || true)"
if [[ -n "$raw_owner_writes" ]]; then
  echo "document owners must register through OwnedEntityRegistrar:" >&2
  echo "$raw_owner_writes" >&2
  exit 1
fi

python3 - <<'PY'
from pathlib import Path

path = Path("crates/projects/folder/outbound/src/pg_project_repo/upload_folder.rs")
source = path.read_text()
document_create = source.split("async fn create_empty_document", 1)[1].split(
    "async fn create_document_share_permission", 1
)[0]
repo = path.parent.with_suffix(".rs").read_text()
register_owned = repo.split("async fn register_owned", 1)[1].split("fn map_project", 1)[0]
if "super::register_owned(" not in document_create or ".register_owned_entity(" not in register_owned:
    raise SystemExit("folder-upload documents must use the owned entity registrar")
for forbidden in ("insert_entity_access_row", "insert_entity("):
    if forbidden in document_create:
        raise SystemExit(f"folder-upload documents contain raw owner write: {forbidden}")
PY

cargo test -p bot_id -p model_owner -p entity_registry_core -p entity_registry_inbound -p entity_registry_outbound --lib
cargo test -p activity_core --lib creation_principal
cargo test -p properties_core --lib entity_property_event
cargo test -p share_permission_db_utils --lib team_share
cargo test -p documents_core -p documents_inbound -p documents_outbound --lib
cargo test -p folder_outbound --lib pg_project_repo
cargo test -p document_storage_service bot_tokens_keep_the_actor_without_inventing_a_user
cargo test --no-run -p agent_tools -p memory_core -p memory_inbound -p memory_outbound -p github_core -p github_inbound -p github_outbound -p document_storage_service \
  -p agent_harness_service -p document_upload_finalizer_handler \
  -p webhook_core -p webhook_inbound -p webhook_outbound -p search_processing_service
