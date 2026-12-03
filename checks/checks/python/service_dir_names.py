"""Every directory directly under services/ is named `<name>_service`.

One suffix makes services findable and tells them apart from crates. Older
services predate the rule and are listed in ALLOWED; the list may only shrink:
renaming one means deleting its entry, and an entry for a directory that no
longer exists fails too.
"""

import sys
from pathlib import Path

ALLOWED = {
    "ai-editing-worker",  # remove in #13216
    "analytics-proxy",  # remove in #13216
    "bots",  # remove in #13216
    "call_recording_preview_handler",  # remove in #13216
    "cla-worker",  # remove in #13216
    "coding-agent-worker",  # remove in #13216
    "connection_gateway",  # remove in #13216
    "dataloss_prevention_handler",  # remove in #13216
    "delete_chat_handler",  # remove in #13216
    "deleted_item_poller",  # remove in #13216
    "document_text_extractor",  # remove in #13216
    "document_upload_finalizer_handler",  # remove in #13216
    "docx_unzip_handler",  # remove in #13216
    "email_focus_worker",  # remove in #13216
    "email_refresh_handler",  # remove in #13216
    "email_scheduled_handler",  # remove in #13216
    "email_sfs_delete_handler",  # remove in #13216
    "email_suppression_handler",  # remove in #13216
    "firecracker_guest_agent",  # remove in #13216
    "firecracker_host",  # remove in #13216
    "image_optimizer",  # remove in #13216
    "lexical-service",  # remove in #13216
    "mcp_auth_proxy",  # remove in #13216
    "mcp-chatgpt-worker",  # remove in #13216
    "notification_retention_handler",  # remove in #13216
    "organization_retention_handler",  # remove in #13216
    "organization_retention_trigger",  # remove in #13216
    "search_freshness_probe",  # remove in #13216
    "search_upload_handler",  # remove in #13216
    "sha_cleanup_worker",  # remove in #13216
    "slack_import_worker",  # remove in #13216
    "sync-service",  # remove in #13216
    "transcription",  # remove in #13216
    "upload_extractor_lambda_handler",  # remove in #13216
    "upload_extractor_lambda_trigger",  # remove in #13216
    "user_link_cleanup_handler",  # remove in #13216
    "websocket-service",  # remove in #13216
    "worker_trigger",  # remove in #13216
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
