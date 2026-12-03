"""Every crate family under crates/ is split hexagonally, or says why not.

A family `crates/<group>/<name>` is split when it has `core/` (`<name>_core`),
`inbound/` and `outbound/` (`<name>_inbound`, `<name>_outbound`) for the sides
it has, and a facade package at the root that only re-exports. The domain lives
in core, so no library keeps `src/domain`, `src/inbound` or `src/outbound`.
Dependencies point inward: core depends on no adapter, and inbound may use
only its own family's outbound as a dev-dependency.

A family that is not split, or a split one without a side, is listed in
EXCLUSIONS with one reason from REASONS. Entries that no longer apply fail, so
the list shrinks as families are split.
"""
import re
import sys
import tomllib
from pathlib import Path

from crate_layout import dependency_tables, workspace_members

SIDES = ("core", "inbound", "outbound")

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
    "crates/accounts/microsoft_oauth_grant_db_utils": "not_hexagonal",
    "crates/accounts/mobile_welcome_email_db_client": "not_hexagonal",
    "crates/accounts/password_events": "not_hexagonal",
    "crates/accounts/password_import": "not_hexagonal",
    "crates/accounts/password_import_wasm": "wasm",
    "crates/agents/agent_api_keys": "no_inbound",
    "crates/agents/agent_credentials": "not_hexagonal",
    "crates/agents/agent_fold": "no_outbound",
    "crates/agents/agent_fold_wasm": "wasm",
    "crates/agents/agent_mail_events": "not_hexagonal",
    "crates/agents/agent_prompts": "not_hexagonal",
    "crates/agents/agent_runtime_protocol": "no_inbound",
    "crates/agents/agent_session_realtime": "no_inbound",
    "crates/agents/agent_trigger": "no_inbound",
    "crates/agents/claude_fold": "not_hexagonal",
    "crates/agents/code_execution": "no_inbound",
    "crates/agents/code_mode_assets": "not_hexagonal",
    "crates/agents/codex_connection": "no_inbound",
    "crates/agents/codex_fold": "not_hexagonal",
    "crates/agents/computer_screen": "no_inbound",
    "crates/agents/cursor_api_key": "not_hexagonal",
    "crates/agents/dynamic_ui": "not_hexagonal",
    "crates/agents/harnessd": "not_hexagonal",
    "crates/agents/harnessd_protocol": "types",
    "crates/agents/macrod": "binary",
    "crates/agents/routine_program": "not_hexagonal",
    "crates/agents/suggestions_db_utils": "not_hexagonal",
    "crates/agents/system_skills": "not_hexagonal",
    "crates/agents/teammate_work_log": "no_inbound",
    "crates/ai/agent_loop": "not_hexagonal",
    "crates/ai/agent_tools": "not_hexagonal",
    "crates/ai/ai_toolset": "not_hexagonal",
    "crates/ai/attachment": "not_hexagonal",
    "crates/ai/embedding": "not_hexagonal",
    "crates/ai/jev_classifier": "no_inbound",
    "crates/ai/mcp_toolset": "not_hexagonal",
    "crates/ai/shown_text": "not_hexagonal",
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
    "crates/billing/teammate_billing": "no_inbound",
    "crates/clients/analytics_client": "client",
    "crates/clients/anthropic": "client",
    "crates/clients/authentication_service_client": "client",
    "crates/clients/cache-bench": "testing",
    "crates/clients/cache-core": "not_hexagonal",
    "crates/clients/cache-diff-fuzz": "testing",
    "crates/clients/cache-schema": "not_hexagonal",
    "crates/clients/cache-turso": "not_hexagonal",
    "crates/clients/cache-wasm": "wasm",
    "crates/clients/computer_wake_client": "client",
    "crates/clients/connect_client": "client",
    "crates/clients/connection_gateway_client": "client",
    "crates/clients/document_storage_service_client": "client",
    "crates/clients/email_service_client": "client",
    "crates/clients/firecracker_host_api": "client",
    "crates/clients/fusionauth": "client",
    "crates/clients/gmail_client": "client",
    "crates/clients/lexical_client": "client",
    "crates/clients/loops_client": "client",
    "crates/clients/macro_cache_client": "client",
    "crates/clients/macro_redis": "client",
    "crates/clients/macro_sha_count_client": "client",
    "crates/clients/openbao_client": "client",
    "crates/clients/opensearch_client": "client",
    "crates/clients/opensearch_query_builder": "client",
    "crates/clients/predicate_index": "not_hexagonal",
    "crates/clients/search_service_client": "client",
    "crates/clients/static_file_service_client": "client",
    "crates/clients/stripe_sdk_types": "types",
    "crates/clients/sync_service_client": "client",
    "crates/clients/turso-opfs": "not_hexagonal",
    "crates/comms/comms_db_client": "not_hexagonal",
    "crates/comms/connection": "no_inbound",
    "crates/comms/media_shape": "not_hexagonal",
    "crates/comms/mention_utils": "not_hexagonal",
    "crates/databases/database_sql_engine": "not_hexagonal",
    "crates/databases/database_sql_runner": "no_outbound",
    "crates/databases/database_sql_wasm": "wasm",
    "crates/databases/properties_service": "not_hexagonal",
    "crates/databases/saved_views": "no_inbound",
    "crates/databases/system_properties": "no_inbound",
    "crates/documents/document_sync": "no_outbound",
    "crates/documents/lexical_mention_extractor": "not_hexagonal",
    "crates/email/email_api_client": "no_inbound",
    "crates/email/email_db_client": "not_hexagonal",
    "crates/email/email_formatting": "not_hexagonal",
    "crates/email/email_utils": "not_hexagonal",
    "crates/email/email_validator": "not_hexagonal",
    "crates/email/generic_email_domains": "not_hexagonal",
    "crates/email/google_token": "not_hexagonal",
    "crates/email/invite_email": "not_hexagonal",
    "crates/engines/ai_engine_wasm": "wasm",
    "crates/engines/docx_engine": "not_hexagonal",
    "crates/engines/docx_engine_wasm": "wasm",
    "crates/engines/fig_engine": "not_hexagonal",
    "crates/engines/fig_engine_wasm": "wasm",
    "crates/engines/illustrator_engine": "not_hexagonal",
    "crates/engines/pptx_engine": "not_hexagonal",
    "crates/engines/pptx_engine_wasm": "wasm",
    "crates/engines/psd_engine": "not_hexagonal",
    "crates/engines/psd_engine_wasm": "wasm",
    "crates/entities/entity_access_db_utils": "not_hexagonal",
    "crates/entities/entity_access_management": "no_inbound",
    "crates/entities/entity_mutation": ("no_inbound", "no_outbound"),
    "crates/entities/entity_registry_db_utils": "not_hexagonal",
    "crates/entities/roles_and_permissions": "no_inbound",
    "crates/entities/share_permission_db_utils": "not_hexagonal",
    "crates/entities/shared_entity_registry": "not_hexagonal",
    "crates/graphql/complete_graph": "not_hexagonal",
    "crates/graphql/graphql_activity": "not_hexagonal",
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
    "crates/graphql/graphql_properties": "not_hexagonal",
    "crates/graphql/graphql_registered_work": "not_hexagonal",
    "crates/graphql/graphql_scheduled_action": "not_hexagonal",
    "crates/graphql/graphql_soup": "not_hexagonal",
    "crates/graphql/graphql_soup_filter_input": "not_hexagonal",
    "crates/graphql/graphql_time_tracking": "not_hexagonal",
    "crates/graphql/graphql_work_feed": "not_hexagonal",
    "crates/graphql/soup_sync_stream": "not_hexagonal",
    "crates/integrations/git_patch": "not_hexagonal",
    "crates/integrations/import_asana": "client",
    "crates/integrations/import_attio": "no_inbound",
    "crates/integrations/import_clickup": "client",
    "crates/integrations/import_hubspot": "no_inbound",
    "crates/integrations/import_jira": "client",
    "crates/integrations/import_linear": "client",
    "crates/integrations/import_notion": "no_inbound",
    "crates/integrations/import_tracker": "no_inbound",
    "crates/integrations/webhook_signature": "not_hexagonal",
    "crates/macro_db/macro_db_client": "platform",
    "crates/macro_db/macro_db_migrator": "platform",
    "crates/notifications/github_pr_notification_types": "types",
    "crates/notifications/model_notifications": "types",
    "crates/notifications/notification_db_client": "not_hexagonal",
    "crates/notifications/notification_inbox": "no_inbound",
    "crates/platform/broadcast": "platform",
    "crates/platform/datastore_env_vars": "platform",
    "crates/platform/decode_jwt": "platform",
    "crates/platform/ensure_exists": "platform",
    "crates/platform/feature_flags": "no_inbound",
    "crates/platform/genai_telemetry": "platform",
    "crates/platform/ip_extractor": "platform",
    "crates/platform/kafka_util": "platform",
    "crates/platform/macro_auth": "platform",
    "crates/platform/macro_axum_utils": "platform",
    "crates/platform/macro_config": "platform",
    "crates/platform/macro_config_derive": "platform",
    "crates/platform/macro_cors": "platform",
    "crates/platform/macro_entrypoint": "platform",
    "crates/platform/macro_env": "platform",
    "crates/platform/macro_env_var": "platform",
    "crates/platform/macro_event_broker": "no_inbound",
    "crates/platform/macro_event_topics": "platform",
    "crates/platform/macro_middleware": "platform",
    "crates/platform/macro_queues": "platform",
    "crates/platform/macro_tower_layers": "platform",
    "crates/platform/pinned_tls": "platform",
    "crates/platform/pg_conflict_retry": "platform",
    "crates/platform/readonly_pool": "platform",
    "crates/platform/remote_env_var": "platform",
    "crates/platform/serde_utils": "platform",
    "crates/platform/single_flight": "platform",
    "crates/platform/stream": "no_inbound",
    "crates/platform/test_visibility": "testing",
    "crates/platform/upstream_error": "platform",
    "crates/platform/user_events": "platform",
    "crates/platform/worker_rs_otel": "platform",
    "crates/projects/entity_templates": "not_hexagonal",
    "crates/projects/initiative_description": "not_hexagonal",
    "crates/projects/project_templates": "no_inbound",
    "crates/projects/task_dedup": "no_inbound",
    "crates/projects/task_templates": "no_inbound",
    "crates/search/item_filter_index": "not_hexagonal",
    "crates/search/item_filters": "not_hexagonal",
    "crates/search/name_search": "not_hexagonal",
    "crates/search/search_types": "types",
    "crates/search/soup_filter_cache_adapter": "not_hexagonal",
    "crates/search/soup_filter_projection": "not_hexagonal",
    "crates/search/soup_types": "types",
    "crates/search/source_items": "not_hexagonal",
    "crates/search/work_feed": ("no_inbound", "no_outbound"),
    "crates/service_urls/agent_git_service_url": "platform",
    "crates/service_urls/agent_harness_egress_url": "platform",
    "crates/service_urls/agent_harness_service_url": "platform",
    "crates/service_urls/ai_editing_worker_url": "platform",
    "crates/service_urls/api_gateway_url": "platform",
    "crates/service_urls/app_service_url": "platform",
    "crates/service_urls/auth_service_url": "platform",
    "crates/service_urls/calendar_service_url": "platform",
    "crates/service_urls/cognition_public_url": "platform",
    "crates/service_urls/connect_api_url": "platform",
    "crates/service_urls/connection_gateway_url": "platform",
    "crates/service_urls/connection_gateway_websocket_url": "platform",
    "crates/service_urls/contacts_service_url": "platform",
    "crates/service_urls/convert_service_url": "platform",
    "crates/service_urls/dead_simple_api_url": "platform",
    "crates/service_urls/document_cognition_service_url": "platform",
    "crates/service_urls/document_storage_service_url": "platform",
    "crates/service_urls/email_service_url": "platform",
    "crates/service_urls/gmail_api_url": "platform",
    "crates/service_urls/google_calendar_api_url": "platform",
    "crates/service_urls/google_generative_ai_api_url": "platform",
    "crates/service_urls/google_oauth_authorization_url": "platform",
    "crates/service_urls/google_oauth_certs_url": "platform",
    "crates/service_urls/google_oauth_revoke_url": "platform",
    "crates/service_urls/google_oauth_token_info_url": "platform",
    "crates/service_urls/google_oauth_token_url": "platform",
    "crates/service_urls/google_people_api_url": "platform",
    "crates/service_urls/image_proxy_service_url": "platform",
    "crates/service_urls/lexical_service_url": "platform",
    "crates/service_urls/macro_service_urls": "platform",
    "crates/service_urls/mcp_chatgpt_service_url": "platform",
    "crates/service_urls/mcp_public_url": "platform",
    "crates/service_urls/mcp_service_url": "platform",
    "crates/service_urls/microsoft_graph_url": "platform",
    "crates/service_urls/microsoft_login_page_url": "platform",
    "crates/service_urls/microsoft_login_url": "platform",
    "crates/service_urls/notification_service_url": "platform",
    "crates/service_urls/preview_gateway_url": "platform",
    "crates/service_urls/scheduled_action_service_url": "platform",
    "crates/service_urls/search_processing_service_url": "platform",
    "crates/service_urls/service_url": "platform",
    "crates/service_urls/static_file_public_url": "platform",
    "crates/service_urls/static_file_service_url": "platform",
    "crates/service_urls/sync_service_url": "platform",
    "crates/service_urls/telemetry_intake_url": "platform",
    "crates/service_urls/typesafe_api_url": "platform",
    "crates/service_urls/unfurl_service_url": "platform",
    "crates/testing/agent_mailbox_fake_vendor": "testing",
    "crates/testing/capsolver_emulator": "testing",
    "crates/testing/connectors_e2e": "testing",
    "crates/testing/email_e2e": "testing",
    "crates/testing/gmail_emulator": "testing",
    "crates/testing/local_e2e": "testing",
    "crates/testing/local_e2e_test_support": "testing",
    "crates/testing/model_emulator": "types",
    "crates/testing/outlook_emulator": "testing",
    "crates/types/agent_attribution": "types",
    "crates/types/agent_session_id": "types",
    "crates/types/agent_wake": "types",
    "crates/types/ai_tool_annotations": "types",
    "crates/types/bearer_token": "types",
    "crates/types/bot_id": "types",
    "crates/types/bot_token": "types",
    "crates/types/bulk_upload_types": "types",
    "crates/types/calendar_event_id": "types",
    "crates/types/channel_id": "types",
    "crates/types/channel_sender": "types",
    "crates/types/channel_types": "types",
    "crates/types/chat_id": "types",
    "crates/types/chat_message": "types",
    "crates/types/computer_id": "types",
    "crates/types/computer_types": "types",
    "crates/types/connection_gateway_models": "types",
    "crates/types/cowlike": "types",
    "crates/types/database_id": "types",
    "crates/types/databases_types": "types",
    "crates/types/dcs_types": "types",
    "crates/types/document_id": "types",
    "crates/types/document_permission_types": "types",
    "crates/types/document_sub_type": "types",
    "crates/types/email_thread_id": "types",
    "crates/types/email_types": "types",
    "crates/types/entity_access_management_types": "types",
    "crates/types/entity_basic_types": "types",
    "crates/types/entity_kind": "types",
    "crates/types/filter_ast": "types",
    "crates/types/form_id": "types",
    "crates/types/forms_types": "types",
    "crates/types/grouping_types": "types",
    "crates/types/harness_id": "types",
    "crates/types/harness_token": "types",
    "crates/types/id_newtype": "types",
    "crates/types/macro_sync_service_jwt": "types",
    "crates/types/macro_user_id": "types",
    "crates/types/macro_uuid": "types",
    "crates/types/maybe_send": "types",
    "crates/types/message_id": "types",
    "crates/types/message_parent": "types",
    "crates/types/model_error_response": "types",
    "crates/types/model_file_type": "types",
    "crates/types/model_owner": "types",
    "crates/types/model_user": "types",
    "crates/types/natural_time": "types",
    "crates/types/non_empty": "types",
    "crates/types/notification_state": "types",
    "crates/types/opensearch_types": "types",
    "crates/types/pagination_types": "types",
    "crates/types/pairing_id": "types",
    "crates/types/permissions_types": "types",
    "crates/types/project_id": "types",
    "crates/types/properties_types": "types",
    "crates/types/s3_key": "types",
    "crates/types/search_cursor_types": "types",
    "crates/types/sfs_types": "types",
    "crates/types/shared_types": "types",
    "crates/types/soup_property": "types",
    "crates/types/stripe_provider": "types",
    "crates/types/subsequence_match": "types",
    "crates/types/team_id": "types",
    "crates/types/team_types": "types",
    "crates/types/thread_id": "types",
    "crates/types/trigger_context": "types",
    "crates/types/user_quota": "types",
    "crates/whatsapp/whatsapp_e2e": "testing",
    "crates/whatsapp/whatsapp_fake_server": "testing",
    "crates/whatsapp/whatsapp_store_pg": "not_hexagonal",
    "crates/whatsapp/whatsmeow": "client",
    "crates/whatsapp/whatsmeow_proto": "not_hexagonal",
    "crates/whatsapp/whatsmeow_signal": "not_hexagonal",
}


def family_roots(members: list[str]) -> list[str]:
    """`crates/<group>/<name>` for every package at that depth or below it."""
    return sorted({"/".join(m.split("/")[:3]) for m in members
                   if m.startswith("crates/") and len(m.split("/")) >= 3})


def manifest(path: Path) -> dict:
    return tomllib.loads((path / "Cargo.toml").read_text())


def package_name(path: Path) -> str:
    return manifest(path)["package"]["name"]


def lib_source(path: Path) -> Path | None:
    data = manifest(path)
    default = path / "src/lib.rs"
    if "lib" in data:
        return path / data["lib"].get("path", "src/lib.rs")
    if data["package"].get("autolib", True) and default.is_file():
        return default
    return None


def has_bin(path: Path) -> bool:
    data = manifest(path)
    if data.get("bin"):
        return True
    if not data["package"].get("autobins", True):
        return False
    return (
        (path / "src/main.rs").is_file()
        or any(source.is_file() for source in path.glob("src/bin/*.rs"))
        or any(source.is_file() for source in path.glob("src/bin/*/main.rs"))
    )


def has_module(path: Path, module: str) -> bool:
    return (path / "src" / module).is_dir() or (path / "src" / f"{module}.rs").is_file()


def dependencies(path: Path, shared: dict) -> list[tuple[str, str]]:
    """(kind, package name) for every dependency, renames resolved."""
    found = []
    for kind, table in dependency_tables(manifest(path)):
        for key, spec in table.items():
            if isinstance(spec, dict) and spec.get("workspace"):
                spec = shared.get(key, {})
            name = spec.get("package", key) if isinstance(spec, dict) else key
            found.append((kind, name))
    return found


COMMENT_OR_STRING = re.compile(
    r'(?P<block>/\*)|//[^\n]*|(?P<string>r(?P<hashes>\#*)"(?s:.*?)"(?P=hashes)(?!\#)'
    r'|"(?:[^"\\]|\\[\s\S])*")'
)
BLOCK_DELIMITER = re.compile(r"/\*|\*/")


def mask_comments_and_strings(source: str) -> str:
    """Hide brackets and comment markers in Rust docs and attribute strings."""
    parts = []
    index = 0
    while match := COMMENT_OR_STRING.search(source, index):
        parts.append(source[index:match.start()])
        index = match.end()
        if match.group("block"):
            depth = 1
            while depth:
                delimiter = BLOCK_DELIMITER.search(source, index)
                if delimiter is None:
                    raise ValueError("unclosed block comment")
                depth += 1 if delimiter.group() == "/*" else -1
                index = delimiter.end()
        parts.append('""' if match.group("string") else " ")
    parts.append(source[index:])
    return "".join(parts)


def balanced(source: str, start: int, open_: str, close: str) -> int:
    """Index just past the bracket that closes the one at `start`."""
    depth = 0
    for index in range(start, len(source)):
        if source[index] == open_:
            depth += 1
        elif source[index] == close:
            depth -= 1
            if depth == 0:
                return index + 1
    raise ValueError("unbalanced brackets")


# Attributes a facade may carry: conditions, docs, and lints and limits that
# add no code.
FACADE_ATTRIBUTES = {"cfg", "cfg_attr", "doc", "allow", "expect", "warn", "deny",
                     "forbid", "recursion_limit"}
ATTRIBUTE = re.compile(r"#!?\[")
ATTRIBUTE_NAME = re.compile(r"(\w+)\s*(?=\(|=|$)")
USE = re.compile(r"pub\s+use\b[^;{]*(\{)?")
MODULE = re.compile(r"pub\s+mod\s+(?:r#)?\w+\s*\{")


def facade_problem(source: str) -> str | None:
    """None when `source` holds only `pub use`, `pub mod x { pub use ... }`,
    FACADE_ATTRIBUTES and comments; otherwise the first other item."""
    try:
        return facade_items_problem(mask_comments_and_strings(source))
    except ValueError as error:
        return str(error)


def attribute_problem(attribute: str) -> str | None:
    match = ATTRIBUTE_NAME.match(attribute.strip())
    if not match or match.group(1) not in FACADE_ATTRIBUTES:
        return f"attribute `{attribute.strip()}`"
    if match.group(1) != "cfg_attr":
        return None

    # The first argument is the condition. Check every attribute it can enable.
    arguments = attribute[attribute.index("(") + 1:attribute.rindex(")")]
    index = start = 0
    segments = []
    while index < len(arguments):
        char = arguments[index]
        if char == "(":
            index = balanced(arguments, index, "(", ")")
            continue
        if char == ",":
            segments.append(arguments[start:index])
            start = index + 1
        index += 1
    segments.append(arguments[start:])
    for nested in segments[1:]:
        if nested.strip() and (problem := attribute_problem(nested)):
            return problem
    return None


def facade_items_problem(source: str) -> str | None:
    index = 0
    while True:
        while index < len(source) and source[index].isspace():
            index += 1
        if index == len(source):
            return None
        rest = source[index:]
        if (match := ATTRIBUTE.match(rest)):
            close = balanced(source, index + match.end() - 1, "[", "]")
            if problem := attribute_problem(source[index + match.end():close - 1]):
                return problem
            index = close
            continue
        if (match := USE.match(rest)):
            if match.group(1):
                index = balanced(source, index + match.end() - 1, "{", "}")
            else:
                index += match.end()
            end = source.find(";", index)
            if end < 0 or source[index:end].strip():
                return "`pub use` without `;`"
            index = end + 1
            continue
        if (match := MODULE.match(rest)):
            close = balanced(source, index + match.end() - 1, "{", "}")
            inner = facade_items_problem(source[index + match.end():close - 1])
            if inner:
                return inner
            index = close
            continue
        return f"`{' '.join(rest.split()[:3])}`"


def problems(root: Path) -> list[str]:
    root_manifest = tomllib.loads((root / "Cargo.toml").read_text())
    shared = root_manifest["workspace"].get("dependencies", {})
    members = [m for m in workspace_members(root) if m.startswith("crates/")]
    member_set = set(members)
    found = []

    # B1: no library keeps the hexagonal modules in one package.
    for member in members:
        path = root / member
        if lib_source(path) is None:
            continue
        modules = [m for m in ("domain", "inbound", "outbound") if has_module(path, m)]
        if modules:
            listed = ", ".join(f"src/{m}" for m in modules)
            found.append(f"{member}: library has {listed}; split it into "
                         "core/inbound/outbound")

    # B2: every family is split or excluded, with a reason that holds.
    roots = [r for r in family_roots(members) if r != "crates/workspace-hack"]
    for family in roots:
        path = root / family
        reasons = EXCLUSIONS.get(family, ())
        reasons = (reasons,) if isinstance(reasons, str) else reasons
        for reason in reasons:
            if reason not in REASONS:
                found.append(f"{family}: unknown exclusion reason `{reason}`")
        split = f"{family}/core" in member_set
        name = family.rsplit("/", 1)[1]
        if not split:
            if any(f"{family}/{side}" in member_set for side in ("inbound", "outbound")):
                found.append(f"{family}: split family has no core package")
            if family not in member_set:
                continue  # Packages nested deeper: crate_layout.py reports them.
            if not UNSPLIT_REASONS.intersection(reasons):
                found.append(f"{family}: split into core/inbound/outbound, or add it "
                             "to EXCLUSIONS with a reason")
            for reason in ("no_inbound", "no_outbound"):
                if reason in reasons:
                    found.append(f"{family}: excluded as {reason} but has no core/")
            if "not_hexagonal" in reasons and (has_module(path, "ports")
                                               or (path / "src/domain").is_dir()):
                found.append(f"{family}: excluded as not_hexagonal but has "
                             "ports or src/domain; split it")
            if "binary" in reasons:
                if lib_source(path) is not None or has_module(path, "domain"):
                    found.append(f"{family}: excluded as binary but has a lib target "
                                 "or src/domain")
                if not has_bin(path):
                    found.append(f"{family}: excluded as binary but has no bin target")
            continue
        for reason in reasons:
            if reason in UNSPLIT_REASONS:
                found.append(f"{family}: excluded as {reason} but already split; "
                             "remove the entry")
        if family not in member_set:
            found.append(f"{family}: split family has no facade package at its root")
        for side in SIDES:
            side_path = f"{family}/{side}"
            if side_path in member_set:
                if package_name(root / side_path) != f"{name}_{side}":
                    found.append(f"{side_path}: name the package {name}_{side}")
                if side != "core" and f"no_{side}" in reasons:
                    found.append(f"{family}: excluded as no_{side} but has {side}/; "
                                 "remove the entry")
            elif side != "core" and f"no_{side}" not in reasons:
                found.append(f"{family}: has no {side}/; add it, or exclude the "
                             f"family as no_{side}")
        if family in member_set:
            lib = lib_source(path)
            if lib is None or not lib.is_file():
                found.append(f"{family}: facade package has no library source")
            else:
                problem = facade_problem(lib.read_text())
                if problem:
                    found.append(f"{lib.relative_to(root)}: a facade only re-exports; found {problem}")

    for family in EXCLUSIONS:
        if family not in roots:
            found.append(f"{family}: excluded but no such crate family; remove the entry")

    # B4: dependencies point inward.
    for member in members:
        name = package_name(root / member)
        for side in ("core", "inbound"):
            if not name.endswith(f"_{side}"):
                continue
            family = name[: -len(side) - 1]
            for kind, dependency in dependencies(root / member, shared):
                adapter = dependency.endswith(("_inbound", "_outbound"))
                if side == "core" and dependency == f"{family}_outbound":
                    found.append(f"{member}: core depends on its own outbound "
                                 f"({kind}); move the shared types into core")
                elif side == "core" and adapter:
                    found.append(f"{member}: core depends on adapter {dependency} ({kind})")
                elif (side == "core" and kind != "dev-dependencies"
                      and (dependency in ADAPTER_CRATES or dependency.startswith("aws-sdk-"))):
                    found.append(f"{member}: core depends on {dependency}; "
                                 "keep it in an adapter")
                elif (side == "inbound" and dependency.endswith("_outbound")
                      and (kind != "dev-dependencies" or dependency != f"{family}_outbound")):
                    found.append(f"{member}: inbound depends on {dependency} ({kind}); "
                                 "tests may only use their own family's outbound")
    return found


def main() -> int:
    found = problems(Path("."))
    for problem in found:
        print(problem)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
