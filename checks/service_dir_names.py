"""Every directory directly under services/ is named `<name>_service`.

One suffix makes services findable and tells them apart from crates. Older
services predate the rule and are listed in ALLOWED; the list may only shrink:
renaming one means deleting its entry, and an entry for a directory that no
longer exists fails too.
"""

import sys
from pathlib import Path

ALLOWED = {
    "ai-editing-worker",
    "analytics-proxy",
    "bots",
    "call_recording_preview_handler",
    "cla-worker",
    "coding-agent-worker",
    "connection_gateway",
    "dataloss_prevention_handler",
    "delete_chat_handler",
    "deleted_item_poller",
    "document_text_extractor",
    "document_upload_finalizer_handler",
    "docx_unzip_handler",
    "email_focus_worker",
    "email_refresh_handler",
    "email_scheduled_handler",
    "email_sfs_delete_handler",
    "email_suppression_handler",
    "firecracker_guest_agent",
    "firecracker_host",
    "image_optimizer",
    "lexical-service",
    "mcp_auth_proxy",
    "mcp-chatgpt-worker",
    "notification_retention_handler",
    "organization_retention_handler",
    "organization_retention_trigger",
    "search_freshness_probe",
    "search_upload_handler",
    "sha_cleanup_worker",
    "slack_import_worker",
    "sync-service",
    "transcription",
    "upload_extractor_lambda_handler",
    "upload_extractor_lambda_trigger",
    "user_link_cleanup_handler",
    "websocket-service",
    "worker_trigger",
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
        print(f"checks/service_dir_names.py: services/{name} no longer exists; remove it from ALLOWED")
        failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
