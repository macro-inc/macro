"""Check the shape and Cargo dependency boundaries of hexagonal families.

Reusable layers live in core/, inbound/ and outbound/. Operational binaries
live in cli/. Family roots hold guidance and assets. Unsplit packages and
missing adapter sides require current, applicable entries in EXCLUSIONS.
"""
from collections import defaultdict
from dataclasses import dataclass
import re
import shlex
import subprocess
import sys
import tomllib
from pathlib import Path

from crate_layout import LAYERS, dependency_tables, member_shape, workspace_members

SIDES = ("inbound", "outbound")
LAYER_FEATURES = {"domain", "inbound", "outbound", "ports", "sqlx"}

COMPOSITION_ALLOWLIST = {
    "crates/ai/primitives/agent_tools": "composition",
    "crates/databases/properties_service": "composition",
    "crates/graphql/complete_graph": "composition",
}

# Why a family is not split (the first seven), or which side a split family
# never had (the last two).
REASONS = {
    "not_hexagonal": "no domain or ports of its own: a library, an adapter layer "
                     "or a composition crate",
    "types": "shared types only",
    "client": "a client for another service or vendor",
    "platform": "service plumbing: config, auth, telemetry, transport",
    "testing": "test support, emulators or end-to-end suites",
    "wasm": "a wasm build of another crate",
    "binary": "an application with no lib target",
    "no_inbound": "a split family with no inbound adapters",
    "no_outbound": "a split family with no outbound adapters",
}
UNSPLIT_REASONS = set(REASONS) - {"no_inbound", "no_outbound"}

# Core may use these only in tests: they are adapters' concerns.
ADAPTER_CRATES = {"sqlx", "axum", "reqwest", "rdkafka", "redis", "opensearch"}

EXCLUSIONS: dict[str, str | tuple[str, ...]] = {
    "crates/passwords/password_events": "not_hexagonal",
    "crates/passwords/password_realtime": "no_outbound",
    "crates/passwords/import/password_import": "not_hexagonal",
    "crates/passwords/import/password_import_wasm": "wasm",
    "crates/ai/teammates/agent_api_keys": "no_inbound",
    "crates/ai/teammates/agent_credentials": "not_hexagonal",
    "crates/ai/folds/agent_fold": "no_outbound",
    "crates/ai/folds/agent_fold_wasm": "wasm",
    "crates/ai/teammates/agent_approval_events": "types",
    "crates/ai/teammates/agent_mail_events": "not_hexagonal",
    "crates/ai/teammates/agent_mail_realtime": "no_outbound",
    "crates/ai/sessions/agent_prompts": "not_hexagonal",
    "crates/ai/sessions/agent_runtime_protocol": "no_inbound",
    "crates/ai/sessions/agent_session_realtime": "no_inbound",
    "crates/ai/sessions/agent_trigger": "no_inbound",
    "crates/ai/folds/claude_fold": "not_hexagonal",
    "crates/ai/code_mode/agent_language": "not_hexagonal",
    "crates/ai/code_mode/code_execution": "no_inbound",
    "crates/ai/code_mode/code_execution_environment": "no_inbound",
    "crates/ai/code_mode/code_execution_rpc": "client",
    "crates/ai/code_mode/code_execution_sandbox": "not_hexagonal",
    "crates/ai/code_mode/code_mode_assets": "not_hexagonal",
    "crates/ai/cloud_agents/codex_connection": "no_inbound",
    "crates/ai/folds/codex_fold": "not_hexagonal",
    "crates/ai/teammates/computer_screen": "no_inbound",
    "crates/ai/cloud_agents/cursor_api_key": "not_hexagonal",
    "crates/ai/sessions/dynamic_ui": "not_hexagonal",
    "crates/ai/teammates/harnessd": "not_hexagonal",
    "crates/ai/teammates/harnessd_protocol": "types",
    "crates/ai/teammates/teammate_events": "no_inbound",
    "crates/ai/teammates/teammate_guest_protocol": "types",
    "crates/ai/macrod": ("no_inbound", "no_outbound"),
    "crates/ai/routines/routine_program": "not_hexagonal",
    "crates/ai/suggestions/suggestions_db_utils": "not_hexagonal",
    "crates/ai/code_mode/sdk_catalog": "types",
    "crates/ai/code_mode/system_skills": "not_hexagonal",
    "crates/ai/teammates/teammate_work_log": "no_inbound",
    "crates/ai/primitives/agent_loop": "not_hexagonal",
    "crates/ai/primitives/agent_tools": "not_hexagonal",
    "crates/ai/primitives/ai_toolset": "not_hexagonal",
    "crates/ai/primitives/attachment": "not_hexagonal",
    "crates/ai/primitives/embedding": "not_hexagonal",
    "crates/ai/primitives/jev_classifier": "no_inbound",
    "crates/ai/primitives/mcp_toolset": "not_hexagonal",
    "crates/ai/primitives/shown_text": "not_hexagonal",
    "crates/aws/dynamodb_client": "client",
    "crates/aws/lambda_client": "client",
    "crates/aws/macro_aws_config": "platform",
    "crates/aws/s3_client": "client",
    "crates/aws/secretsmanager_client": "client",
    "crates/aws/ses_client": "client",
    "crates/aws/sns_client": "client",
    "crates/aws/sqs_client": "client",
    "crates/aws/sqs_worker": "platform",
    "crates/billing/ai_admission": "not_hexagonal",
    "crates/billing/metering_core": "not_hexagonal",
    "crates/billing/teammate_billing": "no_inbound",
    "crates/clients/vendors/analytics_client": "client",
    "crates/clients/vendors/anthropic": "client",
    "crates/clients/services/authentication_service_rpc": "client",
    "crates/local_cache/cache_bench": "testing",
    "crates/local_cache/cache_core": "not_hexagonal",
    "crates/local_cache/cache_diff_fuzz": "testing",
    "crates/local_cache/cache_schema": "not_hexagonal",
    "crates/local_cache/cache_turso": "not_hexagonal",
    "crates/local_cache/cache_wasm": "wasm",
    "crates/clients/services/agent_harness_rpc": "client",
    "crates/clients/services/connection_gateway_client": "client",
    "crates/clients/services/document_storage_rpc": "client",
    "crates/clients/services/document_storage_service_client": "client",
    "crates/clients/services/email_service_rpc": "client",
    "crates/clients/services/firecracker_host_api": "client",
    "crates/clients/vendors/fusionauth": "client",
    "crates/clients/vendors/gmail_client": "client",
    "crates/clients/services/lexical_client": "client",
    "crates/clients/vendors/loops_client": "client",
    "crates/clients/services/macro_cache_client": "client",
    "crates/clients/vendors/macro_redis": "client",
    "crates/clients/services/macro_sha_count_client": "client",
    "crates/clients/vendors/openbao_client": "client",
    "crates/clients/vendors/opensearch_client": "client",
    "crates/clients/vendors/opensearch_query_builder": "client",
    "crates/local_cache/predicate_index": "not_hexagonal",
    "crates/clients/services/search_processing_rpc": "client",
    "crates/clients/services/static_file_service_client": "client",
    "crates/clients/vendors/stripe_sdk_types": "types",
    "crates/clients/services/sync_service_client": "client",
    "crates/local_cache/turso_opfs": "not_hexagonal",
    "crates/comms/connection": "no_inbound",
    "crates/comms/media_shape": "not_hexagonal",
    "crates/comms/mention_utils": "not_hexagonal",
    "crates/databases/database_sql/database_sql_engine": "not_hexagonal",
    "crates/databases/database_sql/database_sql_runner": "no_outbound",
    "crates/databases/database_sql/database_sql_wasm": "wasm",
    "crates/databases/properties_service": "not_hexagonal",
    "crates/databases/saved_views": "no_inbound",
    "crates/databases/system_properties": "no_inbound",
    "crates/documents/document_sync": "no_outbound",
    "crates/documents/lexical_mention_extractor": "not_hexagonal",
    "crates/email/email_api_client": "no_inbound",
    "crates/email/email_attachments": "no_inbound",
    "crates/email/email_backfill": "no_inbound",
    "crates/email/email_contacts": "no_inbound",
    "crates/email/email_links": "no_inbound",
    "crates/email/email_messages": "no_inbound",
    "crates/email/email_formatting": "not_hexagonal",
    "crates/email/email_inbox_state": "no_inbound",
    "crates/email/email_labels": "no_inbound",
    "crates/email/email_sfs_mappings": "no_inbound",
    "crates/email/email_thread_summary": "no_inbound",
    "crates/email/email_threads": "no_inbound",
    "crates/email/email_utils": "not_hexagonal",
    "crates/email/email_validator": "not_hexagonal",
    "crates/email/generic_email_domains": "not_hexagonal",
    "crates/email/google_token": "not_hexagonal",
    # A library email_service runs in process: its typed inbound ports are core
    # traits (core/src/inbound_ports.rs) the host calls, so it has no inbound adapters.
    "crates/email/imap_engine": "no_inbound",
    "crates/email/invite_email": "not_hexagonal",
    "crates/engines/illustrator/ai_engine_wasm": "wasm",
    "crates/engines/docx/docx_engine": "not_hexagonal",
    "crates/engines/docx/docx_engine_wasm": "wasm",
    "crates/engines/fig/fig_engine": "not_hexagonal",
    "crates/engines/fig/fig_engine_wasm": "wasm",
    "crates/engines/font_db": "not_hexagonal",
    "crates/engines/illustrator/illustrator_engine": "not_hexagonal",
    "crates/engines/pptx/pptx_engine": "not_hexagonal",
    "crates/engines/pptx/pptx_engine_wasm": "wasm",
    "crates/engines/psd/psd_engine": "not_hexagonal",
    "crates/engines/psd/psd_engine_wasm": "wasm",
    "crates/entities/access/entity_access_db_utils": "not_hexagonal",
    "crates/entities/access/entity_access_management": "no_inbound",
    "crates/entities/entity_mutation": ("no_inbound", "no_outbound"),
    "crates/entities/registry/entity_registry_db_utils": "not_hexagonal",
    "crates/entities/access/roles_and_permissions": "no_inbound",
    "crates/entities/access/share_permission_db_utils": "not_hexagonal",
    "crates/entities/registry/shared_entity_registry": "not_hexagonal",
    "crates/graphql/complete_graph": "not_hexagonal",
    "crates/graphql/graphql_activity": "not_hexagonal",
    "crates/graphql/graphql_ai_usage": "not_hexagonal",
    "crates/graphql/graphql_calendar": "not_hexagonal",
    "crates/graphql/graphql_channel": "not_hexagonal",
    "crates/graphql/graphql_common": "not_hexagonal",
    "crates/graphql/graphql_contacts": "not_hexagonal",
    "crates/graphql/graphql_crm": "not_hexagonal",
    "crates/graphql/graphql_databases": "not_hexagonal",
    "crates/graphql/graphql_email": "not_hexagonal",
    "crates/graphql/graphql_entity_mutation": "not_hexagonal",
    "crates/graphql/graphql_favorite": "not_hexagonal",
    "crates/graphql/graphql_initiative": "not_hexagonal",
    "crates/graphql/graphql_notification": "not_hexagonal",
    "crates/graphql/graphql_notification_inbox": "not_hexagonal",
    "crates/graphql/graphql_permission": "not_hexagonal",
    "crates/graphql/graphql_passwords": "not_hexagonal",
    "crates/graphql/graphql_properties": "not_hexagonal",
    "crates/graphql/graphql_registered_work": "not_hexagonal",
    "crates/graphql/graphql_scheduled_action": "not_hexagonal",
    "crates/graphql/graphql_soup": "not_hexagonal",
    "crates/graphql/graphql_soup_filter_input": "not_hexagonal",
    "crates/graphql/graphql_team_agent_mail": "not_hexagonal",
    "crates/graphql/graphql_time_tracking": "not_hexagonal",
    "crates/graphql/graphql_work_feed": "not_hexagonal",
    "crates/graphql/soup_sync_stream": "not_hexagonal",
    "crates/integrations/connector_client": "client",
    "crates/integrations/git_patch": "not_hexagonal",
    # The connector catalog: its composition crate and one adapter crate per source.
    "crates/integrations/integration_catalog": "not_hexagonal",
    "crates/integrations/sources/source_composio": "not_hexagonal",
    "crates/integrations/sources/source_custom": "not_hexagonal",
    "crates/integrations/sources/source_macro_connect": "not_hexagonal",
    "crates/integrations/sources/source_nango": "not_hexagonal",
    "crates/integrations/sources/source_native": "not_hexagonal",
    "crates/integrations/sources/source_pipedream": "not_hexagonal",
    "crates/importers/import_asana": "client",
    "crates/importers/import_attio": "no_inbound",
    "crates/importers/import_clickup": "client",
    "crates/importers/import_drive": "no_inbound",
    "crates/importers/import_hubspot": "no_inbound",
    "crates/importers/import_jira": "client",
    "crates/importers/import_linear": "client",
    "crates/importers/import_notion": "no_inbound",
    "crates/importers/import_tracker": "no_inbound",
    "crates/integrations/webhook_signature": "not_hexagonal",
    "crates/macro_db/macro_db_client": "platform",
    "crates/macro_db/macro_db_migrator": "platform",
    "crates/macro_db/macro_db_operator": "platform",
    "crates/notifications/github_pr_notification_types": "types",
    "crates/notifications/model_notifications": "types",
    "crates/notifications/notification_inbox": "no_inbound",
    "crates/office/conformance": "testing",
    "crates/office/office_assets": "no_inbound",
    "crates/office/opc_core": "not_hexagonal",
    "crates/office/sheets": ("no_inbound", "no_outbound"),
    "crates/office/slides": ("no_inbound", "no_outbound"),
    "crates/office/word": ("no_inbound", "no_outbound"),
    "crates/platform/events/broadcast": "platform",
    "crates/platform/config/datastore_env_vars": "platform",
    "crates/platform/auth/decode_jwt": "platform",
    "crates/platform/http/egress_guard": "platform",
    "crates/platform/db/ensure_exists": "platform",
    "crates/platform/events/event_access": "types",
    "crates/platform/config/feature_flags": "no_inbound",
    "crates/platform/telemetry/genai_telemetry": "platform",
    "crates/platform/http/ip_extractor": "platform",
    "crates/platform/events/kafka_util": "platform",
    "crates/platform/auth/macro_auth": "platform",
    "crates/platform/http/macro_axum_utils": "platform",
    "crates/platform/config/macro_config": "platform",
    "crates/platform/config/macro_config_derive": "platform",
    "crates/platform/http/macro_cors": "platform",
    "crates/platform/macro_entrypoint": "platform",
    "crates/platform/config/macro_env": "platform",
    "crates/platform/config/macro_env_var": "platform",
    "crates/platform/events/macro_event_topics": "platform",
    "crates/platform/http/macro_middleware": "platform",
    "crates/platform/events/macro_queues": "platform",
    "crates/platform/http/macro_rpc": "platform",
    "crates/platform/http/macro_rpc_build": "platform",
    "crates/platform/http/macro_tower_layers": "platform",
    "crates/platform/http/pinned_tls": "platform",
    "crates/platform/http/public_address": "platform",
    "crates/platform/db/pg_conflict_retry": "platform",
    "crates/platform/db/readonly_pool": "platform",
    "crates/platform/config/remote_env_var": "platform",
    "crates/platform/auth/macro_kms": "platform",
    "crates/platform/auth/secret_masking": "not_hexagonal",
    "crates/platform/serde_utils": "platform",
    "crates/platform/db/single_flight": "platform",
    "crates/platform/events/stream": "no_inbound",
    "crates/platform/test_visibility": "testing",
    "crates/platform/http/upstream_error": "platform",
    "crates/platform/events/user_events": "platform",
    "crates/platform/telemetry/worker_rs_otel": "platform",
    "crates/projects/templates/entity_templates": "not_hexagonal",
    "crates/projects/initiative_description": "not_hexagonal",
    "crates/projects/templates/project_templates": "no_inbound",
    "crates/projects/tasks/task_dedup": "no_inbound",
    "crates/projects/templates/task_templates": "no_inbound",
    "crates/local_cache/item_filter_index": "not_hexagonal",
    "crates/search/item_filters": "not_hexagonal",
    "crates/search/name_search": "not_hexagonal",
    "crates/search/search_types": "types",
    "crates/local_cache/soup_filter_cache_adapter": "not_hexagonal",
    "crates/local_cache/soup_filter_projection": "not_hexagonal",
    "crates/search/soup/soup_types": "types",
    "crates/search/source_items": "not_hexagonal",
    "crates/search/feeds/work_feed": ("no_inbound", "no_outbound"),
    "crates/platform/config/service_urls": "platform",
    "crates/testing/agent_git_integration_tests": "testing",
    "crates/testing/agent_mailbox_fake_vendor": "testing",
    "crates/testing/backend_integration_tests": "testing",
    "crates/testing/capsolver_emulator": "testing",
    "crates/testing/connectors_e2e": "testing",
    "crates/testing/email_e2e": "testing",
    "crates/testing/email_rpc_stand_in": "testing",
    "crates/testing/gmail_emulator": "testing",
    "crates/testing/local_e2e": "testing",
    "crates/testing/local_e2e_test_support": "testing",
    "crates/testing/model_emulator": "types",
    "crates/testing/outlook_emulator": "testing",
    "crates/types/models/account_manager_scope": "types",
    "crates/types/models/agent_attribution": "types",
    "crates/types/ids/agent_session_id": "types",
    "crates/types/models/agent_wake": "types",
    "crates/types/models/ai_tool_annotations": "types",
    "crates/types/primitives/bearer_token": "types",
    "crates/types/ids/bot_id": "types",
    "crates/types/models/bulk_upload_types": "types",
    "crates/types/ids/calendar_event_id": "types",
    "crates/types/ids/channel_id": "types",
    "crates/types/models/channel_sender": "types",
    "crates/types/models/channel_types": "types",
    "crates/types/ids/chat_id": "types",
    "crates/types/models/chat_message": "types",
    "crates/types/ids/computer_id": "types",
    "crates/types/models/computer_types": "types",
    "crates/types/models/connection_gateway_models": "types",
    "crates/types/primitives/cowlike": "types",
    "crates/types/ids/database_id": "types",
    "crates/types/models/databases_types": "types",
    "crates/types/models/dcs_types": "types",
    "crates/types/ids/document_id": "types",
    "crates/types/models/document_permission_types": "types",
    "crates/types/models/document_sub_type": "types",
    "crates/types/ids/email_thread_id": "types",
    "crates/types/models/email_types": "types",
    "crates/types/models/entity_access_management_types": "types",
    "crates/types/models/entity_basic_types": "types",
    "crates/types/models/entity_kind": "types",
    "crates/types/primitives/filter_ast": "types",
    "crates/types/ids/form_id": "types",
    "crates/types/models/forms_types": "types",
    "crates/types/primitives/grouping_types": "types",
    "crates/types/ids/harness_id": "types",
    "crates/types/ids/id_newtype": "types",
    "crates/types/models/macro_sync_service_jwt": "types",
    "crates/types/ids/macro_user_id": "types",
    "crates/types/ids/macro_uuid": "types",
    "crates/types/primitives/maybe_send": "types",
    "crates/types/ids/message_id": "types",
    "crates/types/models/message_parent": "types",
    "crates/types/primitives/model_error_response": "types",
    "crates/types/models/model_file_type": "types",
    "crates/types/models/model_owner": "types",
    "crates/types/models/model_user": "types",
    "crates/types/primitives/natural_time": "types",
    "crates/types/primitives/non_empty": "types",
    "crates/types/primitives/phone_number": "types",
    "crates/types/models/notification_state": "types",
    "crates/types/models/opensearch_types": "types",
    "crates/types/primitives/pagination_types": "types",
    "crates/types/ids/pairing_id": "types",
    "crates/types/models/permissions_types": "types",
    "crates/types/ids/project_id": "types",
    "crates/types/models/properties_types": "types",
    "crates/types/primitives/s3_key": "types",
    "crates/types/primitives/search_cursor_types": "types",
    "crates/types/models/sfs_types": "types",
    "crates/types/models/shared_types": "types",
    "crates/types/models/soup_property": "types",
    "crates/types/models/stripe_provider": "types",
    "crates/types/primitives/subsequence_match": "types",
    "crates/types/ids/team_id": "types",
    "crates/types/models/team_types": "types",
    "crates/types/models/trigger_context": "types",
    "crates/types/models/user_quota": "types",
    "crates/testing/whatsapp_e2e": "testing",
    "crates/testing/whatsapp_fake_server": "testing",
    "crates/comms/whatsapp/whatsapp_store_pg": "not_hexagonal",
    "crates/comms/whatsapp/whatsmeow": "client",
    "crates/comms/whatsapp/whatsmeow_proto": "not_hexagonal",
    "crates/comms/whatsapp/whatsmeow_signal": "not_hexagonal",
}


@dataclass
class Dependency:
    kind: str
    key: str
    name: str
    spec: dict


def dependencies(manifest: dict, shared: dict) -> list[Dependency]:
    found = []
    for kind, table in dependency_tables(manifest):
        for key, spec in table.items():
            if isinstance(spec, str):
                spec = {}
            if spec.get("workspace"):
                inherited = shared.get(key, {})
                if isinstance(inherited, dict):
                    spec = {
                        **inherited,
                        **spec,
                        "features": [*inherited.get("features", []), *spec.get("features", [])],
                    }
            found.append(Dependency(kind, key, spec.get("package", key), spec))
    return found


def has_lib(path: Path, manifest: dict) -> bool:
    return "lib" in manifest or (
        manifest["package"].get("autolib", True) and (path / "src/lib.rs").is_file()
    )


def binaries(path: Path, manifest: dict) -> set[str]:
    names = {target["name"] for target in manifest.get("bin", [])}
    if manifest["package"].get("autobins", True):
        explicit_paths = {target.get("path") for target in manifest.get("bin", [])}
        if (path / "src/main.rs").is_file() and "src/main.rs" not in explicit_paths:
            names.add(manifest["package"]["name"])
        for pattern in ("src/bin/*.rs", "src/bin/*/main.rs"):
            for source in path.glob(pattern):
                if source.is_file() and source.relative_to(path).as_posix() not in explicit_paths:
                    names.add(source.parent.name if pattern.endswith("/main.rs") else source.stem)
    return names


def is_exporter(name: str) -> bool:
    return (
        name in {"openapi", "export_types"}
        or name.endswith(("_types", "_openapi"))
    )


def has_module(path: Path, module: str) -> bool:
    return (path / "src" / module).is_dir() or (path / "src" / f"{module}.rs").is_file()


def has_ports(path: Path, manifest: dict) -> bool:
    if has_module(path, "ports"):
        return True
    lib = path / manifest.get("lib", {}).get("path", "src/lib.rs")
    return has_lib(path, manifest) and lib.is_file() and bool(
        re.search(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+ports\s*[;{]",
                  lib.read_text(), re.MULTILINE)
    )


def family_problems(root: Path, family: str, layers: dict[str, str], manifests: dict) -> list[str]:
    path = root / family
    reasons = EXCLUSIONS.get(family, ())
    reasons = (reasons,) if isinstance(reasons, str) else reasons
    found = [
        f"{family}: unknown exclusion reason `{reason}`" for reason in reasons
        if reason not in REASONS
    ]
    if not layers:
        if not UNSPLIT_REASONS.intersection(reasons):
            found.append(f"{family}: split into core/inbound/outbound, or add it "
                         "to EXCLUSIONS with a reason")
        for side in SIDES:
            if f"no_{side}" in reasons:
                found.append(f"{family}: excluded as no_{side} but has no core/")
        if "not_hexagonal" in reasons and (has_ports(path, manifests[family])
                                          or (path / "src/domain").is_dir()):
            found.append(f"{family}: excluded as not_hexagonal but has ports or src/domain; split it")
        if "binary" in reasons:
            if has_lib(path, manifests[family]) or has_module(path, "domain"):
                found.append(f"{family}: excluded as binary but has a lib target or src/domain")
            if not binaries(path, manifests[family]):
                found.append(f"{family}: excluded as binary but has no bin target")
        return found

    if "core" not in layers:
        found.append(f"{family}: split family has no core package")
    for entry in ("Cargo.toml", "src"):
        if (path / entry).exists() or (path / entry).is_symlink():
            found.append(f"{family}/{entry}: remove it from the split family root")
    for reason in UNSPLIT_REASONS.intersection(reasons):
        found.append(f"{family}: excluded as {reason} but already split; remove the entry")
    for side in SIDES:
        if side in layers and f"no_{side}" in reasons:
            found.append(f"{family}: excluded as no_{side} but has {side}/; remove the entry")
        if side not in layers and f"no_{side}" not in reasons:
            found.append(f"{family}: has no {side}/; add it, or exclude the family as no_{side}")

    name = path.name
    for layer, member in layers.items():
        manifest = manifests[member]
        package = manifest["package"]["name"]
        if package != f"{name}_{layer}":
            found.append(f"{member}: name the package {name}_{layer}")
        bins = binaries(root / member, manifest)
        if layer == "cli":
            if has_lib(root / member, manifest) or not bins:
                found.append(f"{member}: cli must have bin targets and no library")
        for bin_name in sorted(bins):
            if layer != "cli" and not is_exporter(bin_name):
                found.append(f"{member}: move operational binary {bin_name} to {family}/cli")
            if layer == "cli" and is_exporter(bin_name):
                found.append(f"{member}: move schema exporter {bin_name} to its owning layer")
    return found


def dependency_problems(member: str, layer: str, family: str, dep: Dependency,
                        facade_names: set[str]) -> list[str]:
    name = dep.name
    kind = dep.kind
    dev = kind == "dev-dependencies"
    found = []
    if name in facade_names:
        found.append(f"{member}: depends on removed facade {name}; depend on its layers")
    if name.endswith("_cli") and (not dev or name != f"{family}_cli"):
        found.append(f"{member}: depends on {name} ({kind}); cli is only for its own tests")
    if layer == "core":
        if name == f"{family}_outbound":
            found.append(f"{member}: core depends on its own outbound ({kind})")
        elif name.endswith(("_inbound", "_outbound")):
            found.append(f"{member}: core depends on adapter {name} ({kind})")
        elif not dev and (name in ADAPTER_CRATES or name.startswith("aws-sdk-")):
            found.append(f"{member}: core depends on {name}; keep it in an adapter")
    if layer == "inbound" and name.endswith("_outbound"):
        if not dev or name != f"{family}_outbound":
            found.append(f"{member}: inbound depends on {name} ({kind}); "
                         "tests may only use their own family's outbound")
    if layer == "outbound" and name.endswith("_inbound"):
        if not dev or name != f"{family}_inbound":
            found.append(f"{member}: outbound depends on {name} ({kind}); "
                         "tests may only use their own family's inbound")
    return found


def layer_feature_bans(layer: str, deps: list[Dependency]) -> set[str]:
    axum_transport = layer in SIDES and any(
        dep.name == "axum" and dep.kind == "dependencies" for dep in deps
    )
    return LAYER_FEATURES | ({"axum"} if layer == "core" or axum_transport else set())


def required_features(manifest: dict) -> set[str]:
    return {
        feature
        for kind in ("bin", "example", "test", "bench")
        for target in manifest.get(kind, [])
        for feature in target.get("required-features", [])
    }


# Raw Cargo commands, and the root `just` recipes that pass their arguments
# to one (tooling/just/rust.just).
CARGO_COMMAND = re.compile(
    r"\b(?:cargo\s+(?:\+\S+\s+)?(?:build|check|clippy|doc|nextest\s+run|run|test)"
    r"|just\s+(?:build|rust-check|clippy|rust-test|rust-nextest))"
    r"\s+([^\n`;&|<>]+)"
)


def cargo_feature_commands(root: Path) -> list[Path]:
    """Tracked developer commands in the trees watched by Conventions."""
    result = subprocess.check_output(
        ["git", "ls-files", "-z", "--", *(
            f":(glob){tree}/**/{name}"
            for tree in ("crates", "services", "tooling")
            for name in ("justfile", "*.just", "AGENTS.md", "README.md")
        )], cwd=root, text=True,
    )
    return [Path(path) for path in result.split("\0") if path]


def command_feature_requests(
    root: Path, manifests: dict, all_dependencies: dict
) -> dict[str, set[str]]:
    """Read literal Cargo feature requests with an identifiable package."""
    members = {manifest["package"]["name"]: member for member, manifest in manifests.items()}
    paths = {member: name for name, member in members.items()}
    aliases = {
        name: {dep.key: dep.name for dep in all_dependencies[member]}
        for name, member in members.items()
    }
    requests = defaultdict(set)
    for file in cargo_feature_commands(root):
        path = root / file
        if not path.is_file():
            continue
        for line in path.read_text().replace("\\\n", " ").splitlines():
            if line.lstrip().startswith("#") or not any(
                flag in line for flag in ("--features", "-F")
            ):
                continue
            for command in CARGO_COMMAND.findall(line):
                try:
                    words = iter(shlex.split(command, comments=True))
                except ValueError:
                    continue
                packages, features = [], []
                manifest_path_given = False
                for word in words:
                    if word == "--":
                        break
                    option, separator, value = word.partition("=")
                    if option == "--manifest-path":
                        manifest_path_given = True
                    if option in ("-p", "--package", "-F", "--features"):
                        value = value if separator else next(words, "")
                        if option in ("-p", "--package"):
                            packages.append(value)
                        else:
                            features.extend(value.replace(",", " ").split())
                if (
                    not manifest_path_given and not packages
                    and (name := paths.get(file.parent.as_posix()))
                ):
                    packages.append(name)
                for package in packages:
                    if package not in members:
                        continue
                    for selector in features:
                        qualifier, slash, feature = selector.partition("/")
                        if not slash:
                            requests[package].add(qualifier)
                        elif qualifier == package:
                            requests[package].add(feature)
                        elif dependency := aliases[package].get(qualifier):
                            requests[dependency].add(feature)
    return requests


def requested_features(root: Path, manifests: dict, all_dependencies: dict) -> dict:
    """Follow requests from Cargo defaults, targets, commands and active dependencies."""
    enabled = command_feature_requests(root, manifests, all_dependencies)
    active_deps = {
        member: {dep.key for dep in deps if not dep.spec.get("optional")}
        for member, deps in all_dependencies.items()
    }
    implicit = {
        member: implicit_features(manifest.get("features", {}), all_dependencies[member])
        for member, manifest in manifests.items()
    }
    for manifest in manifests.values():
        name = manifest["package"]["name"]
        enabled[name].add("default")
        enabled[name].update(required_features(manifest))

    # Propagate local features, dependency activation and dependency features to
    # a fixed point. Weak forwarding (dep?/feature) only acts on active deps.
    changed = True
    while changed:
        changed = False
        for member, manifest in manifests.items():
            name = manifest["package"]["name"]
            aliases = {dep.key: dep.name for dep in all_dependencies[member]}
            features = manifest.get("features", {})
            local_deps = active_deps[member]
            active_before = len(local_deps)
            local_deps.update(implicit[member] & enabled[name])
            for feature in enabled[name].copy():
                for activation in features.get(feature, []):
                    key, slash, forwarded = activation.partition("/")
                    if key.startswith("dep:"):
                        local_deps.add(key.removeprefix("dep:"))
                        continue
                    if slash and not key.endswith("?"):
                        local_deps.add(key)
                    alias = key.rstrip("?")
                    if slash and alias not in local_deps:
                        continue
                    package = aliases.get(alias) if slash else name
                    target = forwarded if slash else key
                    if package and target not in enabled[package]:
                        enabled[package].add(target)
                        changed = True
            changed |= len(local_deps) != active_before
            for dep in all_dependencies[member]:
                if dep.key not in local_deps:
                    continue
                requested = set(dep.spec.get("features", []))
                if not requested <= enabled[dep.name]:
                    enabled[dep.name].update(requested)
                    changed = True
    return enabled


def implicit_features(features: dict, deps: list[Dependency]) -> set[str]:
    optional = {dep.key for dep in deps if dep.spec.get("optional")}
    explicit_optional = {
        entry.removeprefix("dep:")
        for entries in features.values()
        for entry in entries if entry.startswith("dep:")
    }
    return optional - explicit_optional


# Consume comments and strings as tokens so a doc example or string containing
# a feature predicate does not make an empty feature look useful.
RUST_FEATURE_TOKEN = re.compile(
    r'(?P<comment>/\*)|//[^\n]*|r(?P<hashes>#*)"(?s:.*?)"(?P=hashes)(?!#)'
    r'|\bfeature\s*=\s*"(?P<feature>[^"]+)"|"(?:[^"\\]|\\[\s\S])*"'
)
BLOCK_COMMENT_TOKEN = re.compile(r"/\*|\*/")


def rust_features(source: str) -> set[str]:
    found = set()
    offset = 0
    while match := RUST_FEATURE_TOKEN.search(source, offset):
        offset = match.end()
        if feature := match.group("feature"):
            found.add(feature)
        if match.group("comment"):
            depth = 1
            while depth:
                token = BLOCK_COMMENT_TOKEN.search(source, offset)
                if token is None:
                    return found
                offset = token.end()
                depth += 1 if token.group() == "/*" else -1
    return found


def features_with_effects(path: Path, manifest: dict, deps: list[Dependency]) -> set[str]:
    """Find dependency and target switches, plus flags used in Rust cfgs."""
    features = manifest.get("features", {})
    aliases = {dep.key for dep in deps}
    optional = {dep.key for dep in deps if dep.spec.get("optional")}
    active = required_features(manifest) | implicit_features(features, deps)
    for name, entries in features.items():
        if any(
            (entry.startswith("dep:") and entry.removeprefix("dep:") in optional)
            or ("/" in entry and entry.split("/", 1)[0].rstrip("?") in aliases)
            for entry in entries
        ):
            active.add(name)

    pending = features.keys() - active
    if pending:
        sources = [path / "build.rs"]
        for folder in ("src", "tests", "examples", "benches"):
            sources.extend((path / folder).rglob("*.rs"))
        for source in sources:
            if source.is_file():
                active.update(rust_features(source.read_text()))

    while aliases_of_active := {
        name for name, entries in features.items()
        if name not in active and active.intersection(entries)
    }:
        active.update(aliases_of_active)
    return active


def problems(root: Path) -> list[str]:
    shared = tomllib.loads((root / "Cargo.toml").read_text())["workspace"].get("dependencies", {})
    manifests = {
        member: tomllib.loads((root / member / "Cargo.toml").read_text())
        for member in workspace_members(root)
    }
    families: dict[str, dict[str, str]] = {}
    for member in manifests:
        shape = member_shape(member)
        if shape is None:
            continue
        family, layer = shape
        families.setdefault(family, {})
        if layer:
            families[family][layer] = member

    found = []
    used_composition_entries = set()
    layer_members = {
        member: (family, layer)
        for family, layers in families.items()
        for layer, member in layers.items()
    }
    layer_names = {
        manifests[member]["package"]["name"]: layer
        for member, (_, layer) in layer_members.items()
    }
    facade_names = {Path(family).name for family, layers in families.items() if layers}
    all_dependencies = {member: dependencies(data, shared) for member, data in manifests.items()}

    for family, layers in families.items():
        found.extend(family_problems(root, family, layers, manifests))
    for family in sorted(EXCLUSIONS.keys() - families.keys()):
        found.append(f"{family}: excluded but no such crate family; remove the entry")

    enabled = requested_features(root, manifests, all_dependencies)
    banned_features = {
        manifests[member]["package"]["name"]: layer_feature_bans(layer, all_dependencies[member])
        for member, (_, layer) in layer_members.items()
    }
    for member, manifest in manifests.items():
        name = manifest["package"]["name"]
        path = root / member
        deps = all_dependencies[member]
        family_path, layer = layer_members.get(member, (member, ""))
        family = Path(family_path).name
        is_library = has_lib(path, manifest)
        if member.startswith("crates/") and (is_library or EXCLUSIONS.get(member) != "binary"):
            modules = [f"src/{m}" for m in ("domain", *SIDES) if has_module(path, m)]
            if modules:
                found.append(f"{member}: library has {', '.join(modules)}; split it into "
                             "core/inbound/outbound")

        composition_root = (
            layer == "cli" or member.startswith(("services/", "crates/testing/"))
            or EXCLUSIONS.get(member) == "testing"
            or (not is_library and bool(binaries(path, manifest)))
        )
        features = manifest.get("features", {})
        if layer:
            active = features_with_effects(path, manifest, deps)
            for feature in sorted(features.keys() | implicit_features(features, deps)):
                if feature in banned_features[name]:
                    found.append(f"{member}: remove layer feature {feature}")
                elif feature not in active:
                    found.append(f"{member}: feature {feature} switches no optional behaviour")
                elif feature not in enabled[name]:
                    found.append(f"{member}: feature {feature} is never enabled")

        forwarded = defaultdict(set)
        for entries in features.values():
            for entry in entries:
                alias, slash, dependency_feature = entry.partition("/")
                if slash:
                    forwarded[alias.rstrip("?")].add(dependency_feature)

        used_layers = defaultdict(set)
        for dep in deps:
            found.extend(dependency_problems(member, layer, family, dep, facade_names))
            requested = set(dep.spec.get("features", [])) | forwarded[dep.key]
            for feature in sorted(requested & banned_features.get(dep.name, set())):
                found.append(f"{member}: remove request for layer feature {dep.name}/{feature}")
            dependency_layer = layer_names.get(dep.name)
            if dependency_layer in {"core", *SIDES} and dep.kind != "dev-dependencies":
                used_layers[dep.name.rsplit("_", 1)[0]].add(dependency_layer)
        if not composition_root:
            for other_family, layers in sorted(used_layers.items()):
                if layers == {"core", *SIDES}:
                    if COMPOSITION_ALLOWLIST.get(member) == "composition":
                        used_composition_entries.add(member)
                    else:
                        found.append(f"{member}: depends on all three {other_family} layers; "
                                     "compose them in a service, binary or test")

    for member, reason in COMPOSITION_ALLOWLIST.items():
        if reason != "composition":
            found.append(f"{member}: unknown composition allowance `{reason}`")
        elif member not in used_composition_entries:
            found.append(f"{member}: stale composition allowance; remove the entry")
    return found


def main() -> int:
    found = problems(Path("."))
    for problem in found:
        print(problem)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
