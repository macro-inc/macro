"""Every directory directly under services/ is named `<name>_service`.

One suffix makes services findable and tells them apart from crates. Older
services predate the rule and are listed in ALLOWED; the list may only shrink:
renaming one means deleting its entry, and an entry for a directory that no
longer exists fails too.
"""

import sys
from pathlib import Path

ALLOWED = {
    "ai-editing-worker",  # remove in #RENAMES
    "analytics-proxy",  # remove in #RENAMES
    "bots",  # remove in #RENAMES
    "call_recording_preview_handler",  # remove in #RENAMES
    "cla-worker",  # remove in #RENAMES
    "coding-agent-worker",  # remove in #RENAMES
    "connection_gateway",  # remove in #RENAMES
    "dataloss_prevention_handler",  # remove in #RENAMES
    "delete_chat_handler",  # remove in #RENAMES
    "deleted_item_poller",  # remove in #RENAMES
    "document_text_extractor",  # remove in #RENAMES
    "document_upload_finalizer_handler",  # remove in #RENAMES
    "docx_unzip_handler",  # remove in #RENAMES
    "email_focus_worker",  # remove in #RENAMES
    "email_refresh_handler",  # remove in #RENAMES
    "email_scheduled_handler",  # remove in #RENAMES
    "email_sfs_delete_handler",  # remove in #RENAMES
    "email_suppression_handler",  # remove in #RENAMES
    "firecracker_guest_agent",  # remove in #RENAMES
    "firecracker_host",  # remove in #RENAMES
    "image_optimizer",  # remove in #RENAMES
    "lexical-service",  # remove in #RENAMES
    "mcp_auth_proxy",  # remove in #RENAMES
    "mcp-chatgpt-worker",  # remove in #RENAMES
    "notification_retention_handler",  # remove in #RENAMES
    "organization_retention_handler",  # remove in #RENAMES
    "organization_retention_trigger",  # remove in #RENAMES
    "search_freshness_probe",  # remove in #RENAMES
    "search_upload_handler",  # remove in #RENAMES
    "sha_cleanup_worker",  # remove in #RENAMES
    "slack_import_worker",  # remove in #RENAMES
    "sync-service",  # remove in #RENAMES
    "transcription",  # remove in #RENAMES
    "upload_extractor_lambda_handler",  # remove in #RENAMES
    "upload_extractor_lambda_trigger",  # remove in #RENAMES
    "user_link_cleanup_handler",  # remove in #RENAMES
    "websocket-service",  # remove in #RENAMES
    "worker_trigger",  # remove in #RENAMES
}


def main() -> int:
    services = Path("services")
    names = {entry.name for entry in services.iterdir() if entry.is_dir()}
    failed = False
    for name in sorted(names - ALLOWED):
        if not name.endswith("_service"):
            print(f"services/{name}: rename to end in `_service`")
            failed = True
    for name in sorted(ALLOWED - names):
        print(f"checks/checks/python/service_dir_names.py: services/{name} no longer exists; remove it from ALLOWED")
        failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
